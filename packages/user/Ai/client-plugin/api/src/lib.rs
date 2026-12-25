//! Inter-app callers use status, submit, poll, cancel or infer. The remaining
//! methods require AI's own view, verified by the receiving plugin.
//! Can also be used as a local module with the pinned PsiDE Rust SDK.
pub const SERVICE: &str = "ai";

psibase_client_plugin::interface! {
    pub trait Api = "ai" {
        fn login(user: String, service: String, chain: String);
        /// Return the available model, supported formats and active connection.
        fn status() -> String;
        /// Wait for one completion. For longer work use submit and poll.
        fn infer(request: String) -> String;
        /// Queue a JSON request after permission checks. Returns an opaque id.
        fn submit(request: String) -> String;
        /// Read the result of one of this caller's jobs. Terminal reads consume it.
        fn poll(id: String) -> String;
        /// Cancel only this caller's unfinished job.
        fn cancel(id: String);
        /// The following operations belong exclusively to AI's own pages.
        fn connect(config: String) -> String;
        fn disconnect(station: String);
        fn next(station: String) -> String;
        fn complete(station: String, id: String, answer: String, failed: bool);
        fn request(id: String) -> String;
        fn decide(id: String, calls: u32, seconds: u32);
        fn grants() -> String;
        fn revoke(app: String);
    }
}

pub fn provider() -> api::Proxy<psibase_client_plugin::Remote> {
    api::Proxy(psibase_client_plugin::Remote::new(SERVICE).timeout(0))
}
