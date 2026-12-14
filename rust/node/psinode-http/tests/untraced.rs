//! The HTTP server's runs keep no trace: a request's `serve`, the handling
//! of a reply to a request a service sent, and of a WebSocket message. No
//! copy is made there of what one service passes to another or gets back,
//! which may be a secret of the node's vault
//! (`TransactionContext::untraced`). Nobody is given those traces, so a
//! context that keeps one in these files is a mistake; this holds the
//! files to the one constructor.

#[test]
fn the_http_runs_keep_no_trace() {
    for (name, source) in [
        (
            "handle_request.rs",
            include_str!("../src/handle_request.rs"),
        ),
        ("send_request.rs", include_str!("../src/send_request.rs")),
        ("websocket.rs", include_str!("../src/websocket.rs")),
    ] {
        assert!(
            !source.contains("TransactionContext::new("),
            "{name} makes a context that keeps a trace"
        );
        assert!(
            source.contains("TransactionContext::untraced("),
            "{name} makes no context at all: is the run somewhere else now?"
        );
    }
}
