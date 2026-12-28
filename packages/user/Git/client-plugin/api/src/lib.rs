//! Git is a personal, local client plugin. Only the Git view can set grants.
pub const SERVICE: &str = "git";

psibase_client_plugin::interface! {
    pub trait Api = "git" {
        fn login(user: String, service: String, chain: String);
        fn public_key() -> String;
        fn sign_commit(repository: String, expected: String, payload: Vec<u8>) -> String;
        fn sign_tag(repository: String, expected: String, payload: Vec<u8>) -> String;
        fn shared_repositories() -> Vec<String>;
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        fn repository(request: String) -> String;
        fn registered_keys(account: String) -> String;
        fn publish_key(expected: String, revoke: bool);
        fn cmd_create(name: String) -> psibase_client_plugin::command::Progress;
        fn cmd_grant(name: String, app: String, access: String) -> psibase_client_plugin::command::Progress;
        fn cmd_repo(request: String) -> psibase_client_plugin::command::Progress;
        fn cmd_help() -> psibase_client_plugin::command::Progress;
        fn cmd_repositories() -> psibase_client_plugin::command::Progress;
        fn cmd_history(name: String) -> psibase_client_plugin::command::Progress;
        fn cmd_save(name: String, branch: Option<String>) -> psibase_client_plugin::command::Progress;
        fn cmd_fetch(name: String, branch: Option<String>) -> psibase_client_plugin::command::Progress;
        fn cmd_public_key() -> psibase_client_plugin::command::Progress;
        fn cmd_key() -> psibase_client_plugin::command::Progress;
    }
}
