/*
 * MIO C ABI header (C99 / C++11 compatible).
 *
 * Matches the #[repr(C)] types and extern "C" functions in
 * crates/mio-cabi/src/.
 */
#ifndef MIO_H
#define MIO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ------------------------------------------------------------------------- */
/* Status codes                                                              */
/* ------------------------------------------------------------------------- */

typedef int32_t MioStatus;

#define MIO_OK ((MioStatus)0)
#define MIO_INVALID_ARG ((MioStatus)-1)
#define MIO_NULL_POINTER ((MioStatus)-2)
#define MIO_IO_ERROR ((MioStatus)-3)
#define MIO_PROTOCOL_ERROR ((MioStatus)-4)
#define MIO_DISCONNECTED ((MioStatus)-5)
#define MIO_PANIC ((MioStatus)-6)

#define MIO_VERSION_MISMATCH ((MioStatus)1)
#define MIO_UNAUTHORIZED ((MioStatus)2)
#define MIO_INVALID_PAYLOAD ((MioStatus)3)
#define MIO_UNKNOWN_HANDLE ((MioStatus)4)
#define MIO_CAPABILITY_UNSUPPORTED ((MioStatus)5)
#define MIO_POLICY_BLOCKED ((MioStatus)6)
#define MIO_SEAT_YIELDED ((MioStatus)7)
#define MIO_LEASE_CONTESTED ((MioStatus)8)
#define MIO_RATE_LIMITED ((MioStatus)9)
#define MIO_BACKEND_FAULT ((MioStatus)10)

/* ------------------------------------------------------------------------- */
/* Opaque client handle                                                      */
/* ------------------------------------------------------------------------- */

typedef struct MioClient MioClient;

/* ------------------------------------------------------------------------- */
/* Configuration and input structs                                           */
/* ------------------------------------------------------------------------- */

typedef struct MioHelloConfig {
    const char *client_name;
    uint64_t requested_caps;
    uint32_t heartbeat_ms;
    const char *auth_token;
} MioHelloConfig;

typedef struct MioSeatConfig {
    const char *label;
    uint64_t requested_caps;
    uint32_t flags;
    bool overlay_visible;
    bool exclude_from_capture;
    uint32_t rgba_color;
    uint8_t cursor_style;
    const char *badge_text;
    const char *theme_json;
} MioSeatConfig;

typedef struct MioOverlayConfig {
    bool visible;
    bool exclude_from_capture;
    uint32_t rgba_color;
    uint8_t cursor_style;
    const char *badge_text;
    const char *theme_json;
} MioOverlayConfig;

/* Target binding kinds for mio_bind_target (`target_kind`). */
typedef uint8_t MioTargetKind;

#define MIO_TARGET_NONE ((MioTargetKind)0)
#define MIO_TARGET_WINDOW_ID ((MioTargetKind)1)
#define MIO_TARGET_PID ((MioTargetKind)2)
#define MIO_TARGET_CDP_ENDPOINT ((MioTargetKind)3)

/* Lease modes for mio_bind_target (`lease_mode`). */
typedef uint8_t MioLeaseMode;

#define MIO_LEASE_NONE ((MioLeaseMode)0)
#define MIO_LEASE_SHARED_READ_ONLY ((MioLeaseMode)1)
#define MIO_LEASE_EXCLUSIVE ((MioLeaseMode)2)
#define MIO_LEASE_EXCLUSIVE_PREEMPT ((MioLeaseMode)3)

/* Semantic action kinds for MioInputOp.state when kind == SEMANTIC_ACTION. */
typedef uint8_t MioSemanticActionKind;

#define MIO_SEMANTIC_ACTION_INVOKE ((MioSemanticActionKind)1)
#define MIO_SEMANTIC_ACTION_FOCUS ((MioSemanticActionKind)2)
#define MIO_SEMANTIC_ACTION_SCROLL_INTO_VIEW ((MioSemanticActionKind)3)
#define MIO_SEMANTIC_ACTION_TOGGLE ((MioSemanticActionKind)4)
#define MIO_SEMANTIC_ACTION_SELECT ((MioSemanticActionKind)5)

/* 1-byte enum representation matching #[repr(u8)] in Rust. */
typedef uint8_t MioInputOpKind;

#define MIO_INPUT_OP_POINTER_MOVE_ABS ((MioInputOpKind)1)
#define MIO_INPUT_OP_POINTER_MOVE_REL ((MioInputOpKind)2)
#define MIO_INPUT_OP_POINTER_BUTTON ((MioInputOpKind)3)
#define MIO_INPUT_OP_POINTER_SCROLL ((MioInputOpKind)4)
#define MIO_INPUT_OP_TOUCH_CONTACT ((MioInputOpKind)5)
#define MIO_INPUT_OP_KEY_EVENT ((MioInputOpKind)6)
#define MIO_INPUT_OP_TEXT_COMMIT ((MioInputOpKind)7)
#define MIO_INPUT_OP_SEMANTIC_ACTION ((MioInputOpKind)8)

typedef struct MioInputOp {
    MioInputOpKind kind;
    uint32_t region_id;
    float x;
    float y;
    uint32_t code;
    uint8_t state;
    uint16_t modifiers;
    const char *text;
} MioInputOp;

/* 1-byte enum representation matching #[repr(u8)] in Rust. */
typedef uint8_t MioEventKind;

#define MIO_EVENT_NONE ((MioEventKind)0)
#define MIO_EVENT_HUMAN_ACTIVITY ((MioEventKind)1)
#define MIO_EVENT_SEAT_YIELD ((MioEventKind)2)
#define MIO_EVENT_SEAT_RESUME ((MioEventKind)3)
#define MIO_EVENT_DELIVERY_TIER_CHANGED ((MioEventKind)4)
#define MIO_EVENT_POLICY_BLOCKED ((MioEventKind)5)
#define MIO_EVENT_EMERGENCY_STOP ((MioEventKind)6)

typedef struct MioEvent {
    MioEventKind kind;
    uint32_t seat_id;
    uint32_t workspace_id;
    uint64_t window_id;
    uint32_t code;
    float x;
    float y;
} MioEvent;

typedef struct MioFrameAck {
    uint32_t seat_id;
    uint32_t frame_seq;
    uint8_t applied_tier;
    uint32_t latency_us;
    uint16_t status;
} MioFrameAck;

typedef struct MioCaptureFrame {
    uint32_t width;
    uint32_t height;
    uint8_t *data;
    size_t data_len;
} MioCaptureFrame;

/* ------------------------------------------------------------------------- */
/* Exported entry points                                                     */
/* ------------------------------------------------------------------------- */

MioStatus mio_connect(const char *endpoint,
                      const MioHelloConfig *cfg,
                      MioClient **out_client);

MioStatus mio_ping(MioClient *client,
                   uint64_t nonce,
                   uint64_t *out_daemon_time_ns);

MioStatus mio_create_seat(MioClient *client,
                          uint32_t workspace_id,
                          const MioSeatConfig *cfg,
                          uint32_t *out_seat_id);

MioStatus mio_configure_overlay(MioClient *client,
                                uint32_t seat_id,
                                const MioOverlayConfig *cfg);

MioStatus mio_submit_frame(MioClient *client,
                           uint32_t seat_id,
                           uint32_t frame_seq,
                           const MioInputOp *ops,
                           size_t op_count,
                           MioFrameAck *out_ack);

MioStatus mio_poll_event(MioClient *client,
                         uint32_t timeout_ms,
                         MioEvent *out_event);

MioStatus mio_destroy_seat(MioClient *client, uint32_t seat_id);

MioStatus mio_bind_target(MioClient *client,
                          uint32_t seat_id,
                          uint8_t target_kind,
                          const char *target_ref,
                          uint8_t lease_mode,
                          uint8_t *out_resolved_tier,
                          uint32_t *out_lease_id);

MioStatus mio_list_workspaces_json(MioClient *client, char **out_json);

MioStatus mio_list_windows_json(MioClient *client,
                                uint32_t workspace_id,
                                char **out_json);

MioStatus mio_inspect_window_json(MioClient *client,
                                  uint32_t workspace_id,
                                  uint64_t window_id,
                                  uint8_t max_depth,
                                  uint16_t max_elements,
                                  char **out_json);

MioStatus mio_capture_target(MioClient *client,
                             uint32_t workspace_id,
                             uint64_t window_id,
                             uint32_t region_id,
                             uint32_t max_width,
                             MioCaptureFrame *out_frame);

MioStatus mio_resume_emergency_stop(MioClient *client);

/* Transfers an exclusive window lease from one seat to another.
 * Writes resolved_tier and lease_id when the output pointers are non-null. */
MioStatus mio_transfer_lease(MioClient *client,
                             uint32_t from_seat_id,
                             uint32_t to_seat_id,
                             uint64_t window_id,
                             uint8_t *out_resolved_tier,
                             uint32_t *out_lease_id);

/* Acquires a sub-region lock for a seat inside a window.
 * A zero width or height releases any existing lock. Writes lock_id when
 * out_lock_id is non-null. */
MioStatus mio_acquire_region_lock(MioClient *client,
                                 uint32_t seat_id,
                                 uint64_t window_id,
                                 int32_t x,
                                 int32_t y,
                                 uint32_t width,
                                 uint32_t height,
                                 uint32_t *out_lock_id);

void mio_free_string(char *ptr);

void mio_free_bytes(uint8_t *ptr, size_t len);

void mio_disconnect(MioClient *client);

#ifdef __cplusplus
}
#endif

#endif /* MIO_H */
