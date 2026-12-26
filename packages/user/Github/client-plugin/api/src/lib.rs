//! The caller must be the client plugin of the initiating app.
//! Authorize returns an opaque request id. Open github/?request=<id> in Home
//! for approval. Only GitHub's own view can set up Vault or edit other grants.
pub const SERVICE: &str = "github";

psibase_client_plugin::interface! {
    pub trait Api = "github" {
        fn login(user: String, service: String, chain: String);
        fn status(repo: String) -> String;
        fn authorize(repo: String, write: bool) -> String;
        fn poll(id: String) -> String;
        fn release(repo: String);
        /// A JSON-encoded Operation, never a URL, arbitrary body or headers.
        fn execute(repo: String, grant: String, job: String, operation: String) -> String;
        fn cancel(repo: String, job: String);
        // Only github/view can call these methods.
        fn settings() -> String;
        fn request(id: String) -> String;
        fn decide(id: String, allow: bool);
        fn connect(repo: String, write: bool, ticket: String) -> String;
        fn disconnect(repo: String);
        fn revoke(repo: String, app: String);
        fn branches(repo: String, page: u32) -> String;
    }
}

pub fn provider() -> api::Proxy<psibase_client_plugin::Remote> {
    api::Proxy(psibase_client_plugin::Remote::new(SERVICE).timeout(0))
}
