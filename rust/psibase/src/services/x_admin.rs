#[crate::service(name = "x-admin", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, HttpReply, HttpRequest, IPAddress};

    /// Returns true if the account or the remote end of socket is a node admin
    #[action]
    fn isAdmin(
        account: Option<AccountNumber>,
        socket: Option<i32>,
        forwardedFor: Vec<Option<IPAddress>>,
    ) -> bool {
        unimplemented!()
    }

    #[action]
    fn checkAuth(req: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        unimplemented!()
    }

    #[action]
    fn serveSys(req: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        unimplemented!()
    }

    #[action]
    fn startSession() {
        unimplemented!()
    }

    #[action]
    fn options() -> AdminOptionsRow {
        unimplemented!()
    }

    /// Whether this is a node for development and tests: a test node
    /// (started with --insecure-test-mode), a node that has not started
    /// its session, or one that listens to nobody (a chain in the
    /// tester). Called by x-http.
    #[action]
    fn isTestNode() -> bool {
        unimplemented!()
    }

    #[derive(
        Debug, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
    )]
    pub struct AdminOptionsRow {
        p2p: bool,
        hosts: Vec<String>,
        peers: Vec<String>,
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
