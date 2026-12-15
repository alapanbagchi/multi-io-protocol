//! Windows Named Pipe listener and per-connection protocol tasks.

use std::time::Duration;

use anyhow::{Context, Result};
use mio_core::OutgoingMessage;
use mio_proto::{
    Error as ProtoErrorMsg, ErrorCode, Message, FLAG_IS_EVENT, FLAG_IS_RESPONSE, INVALID_ID,
};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::NamedPipeServer;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::framing::{self, FramingError};
use crate::pipe_security::create_secure_pipe_server;
use crate::runtime_commands::{now_ns, BrokerCommand};

pub(crate) fn spawn_server(
    pipe_name: String,
    commands: mpsc::UnboundedSender<BrokerCommand>,
    shutdown: watch::Receiver<bool>,
) -> Result<JoinHandle<Result<()>>> {
    let first = create_secure_pipe_server(&pipe_name, true)
        .with_context(|| format!("failed to create named pipe {pipe_name}"))?;
    Ok(tokio::spawn(async move {
        accept_loop(first, pipe_name, commands, shutdown).await
    }))
}

async fn accept_loop(
    mut server: NamedPipeServer,
    pipe_name: String,
    commands: mpsc::UnboundedSender<BrokerCommand>,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let mut connections = JoinSet::new();
    let result = loop {
        while let Some(joined) = connections.try_join_next() {
            if let Err(err) = joined {
                tracing::warn!(error = %err, "connection task failed");
            }
        }
        tokio::select! {
            biased;
            _ = shutdown.changed() => break Ok(()),
            connected = server.connect() => {
                if let Err(err) = connected {
                    break Err(anyhow::anyhow!("named pipe accept failed: {err}"));
                }
            }
        }
        let next = match create_secure_pipe_server(&pipe_name, false) {
            Ok(next) => next,
            Err(err) => {
                break Err(anyhow::Error::from(err).context("failed to create next pipe instance"));
            }
        };
        let connected = std::mem::replace(&mut server, next);
        let commands = commands.clone();
        connections.spawn(async move {
            handle_connection(connected, commands).await;
        });
    };
    drop(server);

    let joined = tokio::time::timeout(Duration::from_secs(2), async {
        while let Some(joined) = connections.join_next().await {
            if let Err(err) = joined {
                tracing::warn!(error = %err, "connection task failed during shutdown");
            }
        }
    })
    .await;
    if joined.is_err() {
        connections.abort_all();
        while connections.join_next().await.is_some() {}
    }
    result
}
async fn handle_connection(pipe: NamedPipeServer, commands: mpsc::UnboundedSender<BrokerCommand>) {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let hello_envelope = match framing::read_envelope(&mut reader).await {
        Ok(envelope) => envelope,
        Err(FramingError::Eof) => return,
        Err(err) => {
            tracing::debug!(error = %err, "failed to read initial Hello");
            return;
        }
    };
    let req_seq = hello_envelope.header.seq_id;
    let hello = match hello_envelope.message {
        Message::Hello(hello) => hello,
        other => {
            let error = Message::Error(ProtoErrorMsg {
                ref_seq_id: req_seq,
                error_code: ErrorCode::InvalidPayload,
                seat_id: INVALID_ID,
                message: format!(
                    "expected Hello as first message, got opcode 0x{:04X}",
                    other.opcode()
                ),
            });
            let _ =
                framing::write_envelope(&mut writer, req_seq, FLAG_IS_RESPONSE, now_ns(), &error)
                    .await;
            return;
        }
    };
    let (tx, rx) = mpsc::unbounded_channel::<OutgoingMessage>();
    let (reply_tx, reply_rx) = oneshot::channel();
    let register = BrokerCommand::RegisterSession {
        req_seq,
        hello,
        tx,
        reply: reply_tx,
    };
    if commands.send(register).is_err() {
        return;
    }
    let session_id = match reply_rx.await {
        Ok(Ok(session_id)) => session_id,
        Ok(Err(outgoing)) => {
            tracing::warn!("session registration rejected");
            let flags = if outgoing.is_event {
                FLAG_IS_EVENT
            } else {
                FLAG_IS_RESPONSE
            };
            let _ = framing::write_envelope(
                &mut writer,
                outgoing.ref_seq_id,
                flags,
                now_ns(),
                &outgoing.message,
            )
            .await;
            return;
        }
        Err(_) => {
            tracing::warn!("broker closed before registering session");
            return;
        }
    };
    let guard = DisconnectGuard::new(session_id, commands.clone());
    let (cancel_tx, cancel_rx) = watch::channel(false);
    let writer_task = tokio::spawn(write_loop(writer, rx, cancel_tx));
    read_loop(reader, session_id, &commands, cancel_rx).await;
    drop(guard);
    let _ = writer_task.await;
}
async fn write_loop(
    mut writer: WriteHalf<NamedPipeServer>,
    mut rx: mpsc::UnboundedReceiver<OutgoingMessage>,
    cancel_tx: watch::Sender<bool>,
) {
    while let Some(outgoing) = rx.recv().await {
        let flags = if outgoing.is_event {
            FLAG_IS_EVENT
        } else {
            FLAG_IS_RESPONSE
        };
        if let Err(err) = framing::write_envelope(
            &mut writer,
            outgoing.ref_seq_id,
            flags,
            now_ns(),
            &outgoing.message,
        )
        .await
        {
            tracing::debug!(error = %err, "pipe write failed");
            break;
        }
    }
    let _ = cancel_tx.send(true);
}

async fn read_loop(
    mut reader: ReadHalf<NamedPipeServer>,
    session_id: u32,
    commands: &mpsc::UnboundedSender<BrokerCommand>,
    mut cancel_rx: watch::Receiver<bool>,
) {
    loop {
        let envelope = tokio::select! {
            biased;
            _ = cancel_rx.changed() => break,
            result = framing::read_envelope(&mut reader) => match result {
                Ok(envelope) => envelope,
                Err(FramingError::Eof) => break,
                Err(err) => {
                    tracing::debug!(session_id, error = %err, "pipe read ended");
                    break;
                }
            },
        };
        let goodbye = matches!(envelope.message, Message::Goodbye(_));
        let command = BrokerCommand::ClientMessage {
            session_id,
            req_seq: envelope.header.seq_id,
            message: envelope.message,
        };
        if commands.send(command).is_err() {
            break;
        }
        if goodbye {
            break;
        }
    }
}

#[derive(Debug)]
struct DisconnectGuard {
    session_id: u32,
    commands: mpsc::UnboundedSender<BrokerCommand>,
}

impl DisconnectGuard {
    fn new(session_id: u32, commands: mpsc::UnboundedSender<BrokerCommand>) -> Self {
        Self {
            session_id,
            commands,
        }
    }
}

impl Drop for DisconnectGuard {
    fn drop(&mut self) {
        let _ = self.commands.send(BrokerCommand::ClientDisconnected {
            session_id: self.session_id,
        });
    }
}
