//! Inter-app callers use status, models, find_models, submit, poll, cancel or infer. The remaining
//! methods require AI's own view, verified by the receiving plugin.
//! Can also be used as a local module with the pinned PsiDE Rust SDK.
pub const SERVICE: &str = "ai";

use psibase_client_plugin::command::Progress;

psibase_client_plugin::interface! {
    pub trait Api = "ai" {
        fn login(user: String, service: String, chain: String);
        /// Return only models shared with this app. Does not prompt.
        fn status() -> String;
        /// Explicitly ask to share models if none are shared with this app yet.
        fn models() -> String;
        /// Wait for one completion. For longer work use submit and poll.
        fn infer(request: String) -> String;
        /// Queue a JSON request after permission checks. Returns an opaque id.
        fn submit(request: String) -> String;
        /// Run an authorized job in this caller's scope. Terminal reads consume it.
        fn poll(id: String) -> String;
        /// Cancel only this caller's unfinished job.
        fn cancel(id: String);
        /// Silently filter shared models by required capabilities, token limits and USD rates.
        fn find_models(requirements: String) -> String;
        /// The following operations belong exclusively to AI's own pages.
        fn connect(config: String) -> String;
        fn disconnect(station: String);
        fn settings() -> String;
        fn forget();
        fn request(id: String) -> String;
        fn decide(id: String, calls: u32, seconds: u32);
        fn grants() -> String;
        fn revoke(app: String);
        fn forget_provider(provider: String);
        fn decide_tokens(id: String, calls: u32, seconds: u32, tokens: u32);
        fn usage() -> String;
        fn remove_model(station: String);
        fn share(app: String, connections: String);
        fn decide_share(id: String, connections: String);
        /// Read a provider's private inventory for the AI model picker.
        fn list_models(provider: String) -> String;
        /// Add selected model IDs to the private catalog in one transaction.
        fn add_models(config: String);
        // Commands for the owner’s terminal view.
        fn cmd_help() -> Progress;
        fn cmd_models() -> Progress;
        fn cmd_share(app: String, model: String) -> Progress;
        fn cmd_unshare(app: String, model: String) -> Progress;
        fn cmd_connect(provider: String, model: String, origin: Option<String>) -> Progress;
        fn cmd_disconnect(provider: String) -> Progress;
    }
}

pub fn provider() -> api::Proxy<psibase_client_plugin::Remote> {
    api::Proxy(psibase_client_plugin::Remote::new(SERVICE).timeout(0))
}
