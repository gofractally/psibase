//! The key roots directory's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`POST /pql`, the
//! schema at `GET /pql-schema`; the answer is pssz). Anything else is a
//! file of the site, which is the directory's client plugin.
//!
//! WHO MAY READ: ANY SIGNED-IN ACCOUNT, and nobody else. The directory is
//! public among the network's accounts (a root is a public key, and to
//! seal to an account one must read its roots), and the chain's content is
//! not served to a request with no session. A request another app's page
//! made through the node is counted as nobody's, as everywhere.
//!
//! "NO ROOTS" IS AN ANSWER, NOT AN ERROR AND NOT AN EMPTY KEY. Every
//! answer about an account has a `state`:
//!
//! - `roots`: the account has published roots; `roots` holds them.
//! - `no-roots`: the account exists and has published none (it has not
//!   signed in with a passkey since this shipped, or has no passkey).
//!   NOTHING CAN BE SEALED TO IT, and nothing else is to be used in a
//!   root's place: an app may only send it a clear, signed request to
//!   publish (the app's own matter).
//! - `no-account`: the network has no account of that name.
//!
//! Every query is one key lookup an account asked about, at most 64.

#[psibase::service(name = "key-roots+1")]
#[allow(non_snake_case)]
mod service {
    use key_roots::tables::{HistoryTable, RootsTable};
    use psibase::services::{accounts, http_server};
    use psibase::*;

    const KEY_ROOTS: AccountNumber = key_roots::SERVICE;

    /// The most accounts one `rootsOf` asks about.
    pub const MAX_ACCOUNTS: usize = 64;
    pub const SIGN_IN: &str = "permission denied: the key roots are read by a signed-in account";

    pub const STATE_ROOTS: &str = "roots";
    pub const STATE_NO_ROOTS: &str = "no-roots";
    pub const STATE_NO_ACCOUNT: &str = "no-account";

    type Answer<T> = Result<T, String>;

    /// A pair of roots. A root is 65 bytes, as hex: a compressed point of
    /// secp256k1, then its chain code. `replaced_at`: 0 for the pair the
    /// account has now.
    #[derive(psio::GraphqlObject)]
    pub struct Roots {
        pub account: AccountNumber,
        pub version: u32,
        pub suite: u32,
        pub enc_root: String,
        pub sig_root: String,
        pub set_at: u32,
        pub replaced_at: u32,
    }

    /// What the directory says of an account name. `state`: `roots`,
    /// `no-roots` or `no-account` (above); `roots` is there for the first
    /// only.
    #[derive(psio::GraphqlObject)]
    pub struct Entry {
        pub account: AccountNumber,
        pub state: String,
        pub roots: Option<Roots>,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn signed_in(&self) -> Answer<()> {
            self.user.map(|_| ()).ok_or_else(|| SIGN_IN.to_string())
        }

        fn entry(&self, table: &RootsTable, account: AccountNumber) -> Entry {
            let roots = table.get_index_pk().get(&account).map(|row| Roots {
                account: row.account,
                version: row.version,
                suite: row.suite as u32,
                enc_root: psio::hex::to_hex_lower(&row.enc_root),
                sig_root: psio::hex::to_hex_lower(&row.sig_root),
                set_at: row.set_at,
                replaced_at: 0,
            });
            // (A row is set by a transaction the account signed: it exists.)
            let state = if roots.is_some() {
                STATE_ROOTS
            } else if account.value != 0 && accounts::Wrapper::call().exists(account) {
                STATE_NO_ROOTS
            } else {
                STATE_NO_ACCOUNT
            };
            Entry {
                account,
                state: state.to_string(),
                roots,
            }
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// What the directory says of one account.
        fn roots(&self, account: AccountNumber) -> Answer<Entry> {
            self.signed_in()?;
            Ok(self.entry(&RootsTable::with_service(KEY_ROOTS), account))
        }

        /// The same of up to 64 accounts, in the order asked.
        fn rootsOf(&self, accounts: Vec<AccountNumber>) -> Answer<Vec<Entry>> {
            self.signed_in()?;
            if accounts.len() > MAX_ACCOUNTS {
                return Err("at most 64 accounts".to_string());
            }
            let table = RootsTable::with_service(KEY_ROOTS);
            Ok(accounts
                .iter()
                .map(|account| self.entry(&table, *account))
                .collect())
        }

        /// The pair an account had at `version`: the one it has now, or
        /// one that was replaced. None: it never had that version.
        fn rootAt(&self, account: AccountNumber, version: u32) -> Answer<Option<Roots>> {
            self.signed_in()?;
            if let Some(now) = self
                .entry(&RootsTable::with_service(KEY_ROOTS), account)
                .roots
            {
                if now.version == version {
                    return Ok(Some(now));
                }
            }
            Ok(HistoryTable::with_service(KEY_ROOTS)
                .get_index_pk()
                .get(&(account, version))
                .map(|row| Roots {
                    account: row.account,
                    version: row.version,
                    suite: row.suite as u32,
                    enc_root: psio::hex::to_hex_lower(&row.enc_root),
                    sig_root: psio::hex::to_hex_lower(&row.sig_root),
                    set_at: row.set_at,
                    replaced_at: row.replaced_at,
                }))
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );

        // A session of another host, or a request another app's page made
        // through the node, is nobody's.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app
            && request
                .host
                .eq_ignore_ascii_case(&format!("key-roots.{root}")))
        .then_some(user)
        .flatten();

        let root = Query { user };
        serve_pql(&request, &root).or_else(|| psibase::serve_site(&request, "site"))
    }
}
