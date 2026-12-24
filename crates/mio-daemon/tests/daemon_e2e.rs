#![cfg(windows)]
//! End-to-end Named Pipe integration test for `mio-daemon`.

use std::process;

use mio_client::{ClientConfig, ClientError, MioClient};
use mio_daemon::{run_daemon, DaemonArgs};
use mio_proto::{
    AnnotationKind, CreateSeat, ErrorCode, InputFrame, InputOp, OsKind, OverlayConfig, CAP_ALL,
    REGION_FLAG_PRIMARY, SHARED_DESKTOP_WORKSPACE_ID,
};

fn test_daemon_args(pipe: String) -> DaemonArgs {
    DaemonArgs {
        pipe,
        config: None,
        no_overlay: true,
        no_human_watcher: true,
        no_tray: true,
        idle_threshold_ms: 1500,
        uia_timeout_ms: 500,
        privacy_redact: true,
        log_level: "warn".to_owned(),
        cursor_theme: "dart".to_owned(),
        cursor_theme_file: None,
        auth_token: None,
        auth_token_file: None,
        audit_log: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn daemon_end_to_end_lifecycle() {
    let pipe = format!(r"\\.\pipe\mio-daemon-e2e-{}", process::id());
    let handle = run_daemon(test_daemon_args(pipe.clone()))
        .await
        .expect("start daemon");

    let client_pipe = pipe.clone();
    let client_task = tokio::task::spawn_blocking(move || run_client(&client_pipe));
    let client_outcome = client_task.await;
    let shutdown_outcome = handle.shutdown().await;

    if let Err(err) = client_outcome {
        panic!("client task failed: {err}");
    }
    shutdown_outcome.expect("clean daemon shutdown");
}

fn run_client(endpoint: &str) {
    let config = ClientConfig {
        endpoint: endpoint.to_owned(),
        client_name: "mio-daemon-e2e".to_owned(),
        ..ClientConfig::default()
    };
    let mut client = MioClient::connect(config).expect("Hello / HelloAck handshake");
    let ack = client.hello_ack();
    assert_ne!(client.session_id(), 0, "session_id must be assigned");
    assert_eq!(ack.os_kind, OsKind::Windows);
    assert!(!ack.daemon_version.is_empty());
    assert_ne!(ack.granted_caps, 0);

    let nonce = 0x0123_4567_89AB_CDEF;
    let pong = client.ping(nonce).expect("Ping / Pong");
    assert_eq!(pong.nonce, nonce);

    let workspaces = client.list_workspaces().expect("ListWorkspaces");
    let shared = workspaces
        .iter()
        .find(|workspace| workspace.workspace_id == SHARED_DESKTOP_WORKSPACE_ID)
        .expect("SharedDesktop workspace must exist");
    assert!(
        !shared.regions.is_empty(),
        "SharedDesktop must expose at least one region"
    );
    let region = shared
        .regions
        .iter()
        .find(|region| region.flags & REGION_FLAG_PRIMARY != 0)
        .or_else(|| shared.regions.first())
        .expect("select a region")
        .clone();

    let windows = client
        .list_windows(SHARED_DESKTOP_WORKSPACE_ID)
        .expect("ListWindows");
    let _ = windows.len();

    let created = client
        .create_seat(CreateSeat {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            label: "e2e-seat".to_owned(),
            requested_caps: CAP_ALL,
            flags: 0,
            overlay: OverlayConfig {
                visible: true,
                exclude_from_capture: true,
                rgba_color: 0x2E_A8_FF_FF,
                cursor_style: 0,
                badge_text: "e2e".to_owned(),
                theme_json: "dark-core".to_owned(),
            },
        })
        .expect("CreateSeat");
    let seat_id = created.seat_id;
    assert_ne!(seat_id, 0);

    client
        .configure_overlay(
            seat_id,
            OverlayConfig {
                visible: true,
                exclude_from_capture: true,
                rgba_color: 0xFF_3B_30_FF,
                cursor_style: 2,
                badge_text: "e2e-2".to_owned(),
                theme_json: r#"{"name":"e2e-custom","points":[[0.0,0.0],[12.0,4.0],[4.0,12.0]],"fill":"dark-core"}"#.to_owned(),
            },
        )
        .expect("ConfigureOverlay");

    let x = (region.width.max(1) as f32 / 2.0).max(1.0);
    let y = (region.height.max(1) as f32 / 2.0).max(1.0);
    let ack = client
        .submit_frame(InputFrame {
            seat_id,
            frame_seq: 1,
            ops: vec![
                InputOp::PointerMoveAbs {
                    region_id: region.region_id,
                    x,
                    y,
                },
                InputOp::OverlayAnnotate {
                    kind: AnnotationKind::HighlightRect,
                    x: x - 16.0,
                    y: y - 16.0,
                    w: 32.0,
                    h: 32.0,
                    ttl_ms: 500,
                    text: "e2e".to_owned(),
                },
            ],
        })
        .expect("SubmitFrame");
    assert_eq!(ack.seat_id, seat_id);
    assert_eq!(ack.frame_seq, 1);
    assert_eq!(ack.status, 0);

    client.destroy_seat(seat_id).expect("DestroySeat");
    client.ping(7).expect("Ping after DestroySeat");
    client.goodbye(0).expect("Goodbye");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn daemon_auth_token_rejects_missing_and_wrong_tokens() {
    let pipe = format!(r"\\.\pipe\mio-daemon-auth-{}", process::id());
    let mut args = test_daemon_args(pipe.clone());
    args.auth_token = Some("correct-secret".to_owned());
    let handle = run_daemon(args).await.expect("start auth daemon");

    let client_pipe = pipe.clone();
    let outcome = tokio::task::spawn_blocking(move || run_auth_client(&client_pipe)).await;
    let shutdown = handle.shutdown().await;
    outcome.expect("auth client task panicked");
    shutdown.expect("clean daemon shutdown");
}

fn run_auth_client(endpoint: &str) {
    let connect = |name: &str, token: &[u8]| {
        MioClient::connect(ClientConfig {
            endpoint: endpoint.to_owned(),
            client_name: name.to_owned(),
            auth_token: token.to_vec(),
            ..ClientConfig::default()
        })
    };
    let missing = connect("missing-token", b"");
    assert!(
        matches!(
            missing,
            Err(ClientError::DaemonError(ErrorCode::Unauthorized, _))
        ),
        "missing token must be rejected with Unauthorized"
    );
    let wrong = connect("wrong-token", b"wrong-secret");
    assert!(
        matches!(
            wrong,
            Err(ClientError::DaemonError(ErrorCode::Unauthorized, _))
        ),
        "wrong token must be rejected with Unauthorized"
    );
    let mut client = connect("right-token", b"correct-secret").expect("right token connects");
    assert_ne!(client.session_id(), 0);
    client.ping(99).expect("Ping with auth token");
    client.goodbye(0).expect("Goodbye with auth token");
}
