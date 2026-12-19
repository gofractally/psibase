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
//! A batch asks about at most 64 accounts. Hashed numbers require one
//! extra read from Accounts to compare the registered spelling.
//!
//! AN APP'S KEY AND FIRST CONTACT (`../APP-KEYS-DESIGN.md`): `account` and
//! `keysOf`, read by the same accounts and no others. What `keysOf` says
//! of an account, for the app named:
//!
//! - `key`: the account published a key for the app; `kind` and `key`
//!   hold it. SEAL TO THAT.
//! - `first-contact`: no key for this app, and the account has a
//!   first-contact key: the sender derives the app's child of it and
//!   seals to that.
//! - `no-keys`: the account exists and has neither. Nothing can be sealed
//!   to it in this app, and nothing else is used in a key's place.
//! - `no-account`: the network has no account of that name.
//!
//! `first_contact` is there whenever the account has one, whatever the
//! state. `keysOf` reads two key rows per account, at most 64 accounts.
//!
//! WHAT A READER LEARNS, plainly: any signed-in account can ask, of any
//! account and any app it names, whether that account has a key there.

#[psibase::service(name = "key-roots+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use key_roots::tables::{AccountTable, AppKeyTable, HistoryTable, RootsTable};
    use psibase::services::{accounts, http_server};
    use psibase::*;

    const KEY_ROOTS: AccountNumber = key_roots::SERVICE;

    /// The most accounts one `rootsOf` asks about.
    pub const MAX_ACCOUNTS: usize = 64;
    pub const SIGN_IN: &str = "permission denied: the key roots are read by a signed-in account";

    pub const STATE_ROOTS: &str = "roots";
    pub const STATE_NO_ROOTS: &str = "no-roots";
    pub const STATE_NO_ACCOUNT: &str = "no-account";
    pub const STATE_KEY: &str = "key";
    pub const STATE_FIRST_CONTACT: &str = "first-contact";
    pub const STATE_NO_KEYS: &str = "no-keys";

    type Answer<T> = Result<T, String>;

    /// A pair of roots. A root is 65 bytes, as hex: a compressed point of
    /// secp256k1, then its chain code. `replaced_at`: 0 for the pair the
    /// account has now.
    #[derive(psio::GraphqlObject)]
    pub struct Roots {
        pub account: String,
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
        pub account: String,
        pub state: String,
        pub roots: Option<Roots>,
    }

    /// An account's first-contact key. `state`: `first-contact` (it has
    /// one: `version`, `suite` and `first_contact`, 65 bytes as hex),
    /// `no-keys` or `no-account` (then 0, 0 and no text).
    #[derive(psio::GraphqlObject)]
    pub struct AccountKeys {
        pub account: String,
        pub state: String,
        pub version: u32,
        pub suite: u32,
        pub first_contact: String,
        /// The account's statement key (hex, 33 bytes), or no text: none
        /// is published.
        // (Nothing makes or uses one yet.)
        pub statement: String,
    }

    /// What to seal to for an account in one app. `state`: above. `kind`
    /// and `key` (hex) are the app's published key, 1 a plain key of 33
    /// bytes, 2 an extended one of 65; 0 and no text where there is none.
    /// `first_contact` (hex, 65 bytes): the account's, where it has one.
    #[derive(psio::GraphqlObject)]
    pub struct KeyEntry {
        pub account: String,
        pub state: String,
        pub kind: u32,
        pub key: String,
        pub first_contact: String,
    }

    /// One of the asking account's own published keys.
    #[derive(psio::GraphqlObject)]
    pub struct OwnKey {
        pub app: String,
        pub kind: u32,
        pub key: String,
    }

    /// The most rows `myAppKeys` answers, and the most app keys
    /// `myPublishedKeys` does.
    pub const MAX_OWN_KEYS: usize = 256;

    /// One of the asking account's own published key rows, as its panel
    /// lists it: `kind` 1 or 2, its key for `app`; `kind` 3, its own row
    /// (its first-contact key), and `kind` 4, its key roots, both with no
    /// app (`app` is empty). The numbers are `key-roots-core`'s.
    #[derive(psio::GraphqlObject)]
    pub struct OwnRow {
        pub app: String,
        pub kind: u32,
    }

    /// What `myPublishedKeys` answers.
    #[derive(psio::GraphqlObject)]
    pub struct OwnRows {
        pub rows: Vec<OwnRow>,
        /// The account has more app keys than the 256 that are listed.
        pub more: bool,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    // The client checks that each returned name matches its request exactly.
    // Protect that check by comparing hashes to their registered spelling.
    // Missing accounts still echo the requested name with `no-account`.
    fn checked_name(name: &str) -> Answer<AccountNumber> {
        let id = AccountNumber::from_exact(name).map_err(|_| "invalid account name")?;
        if id.is_hashed() {
            if name.starts_with('#') {
                return Err("expected a full account name".into());
            }
            if let Some(row) = accounts::Wrapper::call().getAccount(id) {
                if row.display_name() != name {
                    return Err("account name does not match the registry".into());
                }
            }
        }
        Ok(id)
    }

    /// `no-keys` or `no-account`: what is said of a name with no row.
    fn without(account: AccountNumber) -> &'static str {
        if account.value != 0 && accounts::Wrapper::call().exists(account) {
            STATE_NO_KEYS
        } else {
            STATE_NO_ACCOUNT
        }
    }

    impl Query {
        fn signed_in(&self) -> Answer<()> {
            self.user.map(|_| ()).ok_or_else(|| SIGN_IN.to_string())
        }

        fn entry(&self, table: &RootsTable, name: String, account: AccountNumber) -> Entry {
            let roots = table.get_index_pk().get(&account).map(|row| Roots {
                account: name.clone(),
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
                account: name,
                state: state.to_string(),
                roots,
            }
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// What the directory says of one account.
        fn roots(&self, account: String) -> Answer<Entry> {
            self.signed_in()?;
            let id = checked_name(&account)?;
            Ok(self.entry(&RootsTable::with_service(KEY_ROOTS), account, id))
        }

        /// The same of up to 64 accounts, in the order asked.
        fn rootsOf(&self, accounts: Vec<String>) -> Answer<Vec<Entry>> {
            self.signed_in()?;
            if accounts.len() > MAX_ACCOUNTS {
                return Err("at most 64 accounts".to_string());
            }
            let table = RootsTable::with_service(KEY_ROOTS);
            accounts
                .into_iter()
                .map(|name| {
                    let id = checked_name(&name)?;
                    Ok(self.entry(&table, name, id))
                })
                .collect()
        }

        /// An account's first-contact key.
        fn account(&self, account: String) -> Answer<AccountKeys> {
            self.signed_in()?;
            let id = checked_name(&account)?;
            let row = AccountTable::with_service(KEY_ROOTS)
                .get_index_pk()
                .get(&id);
            Ok(match row {
                Some(row) => AccountKeys {
                    account,
                    state: STATE_FIRST_CONTACT.to_string(),
                    version: row.version,
                    suite: row.suite as u32,
                    first_contact: psio::hex::to_hex_lower(&row.first_contact),
                    statement: row
                        .statement
                        .as_deref()
                        .map_or(String::new(), psio::hex::to_hex_lower),
                },
                None => AccountKeys {
                    account,
                    state: without(id).to_string(),
                    version: 0,
                    suite: 0,
                    first_contact: String::new(),
                    statement: String::new(),
                },
            })
        }

        /// What to seal to, in `app`, for each of up to 64 accounts, in
        /// the order asked.
        fn keysOf(&self, accounts: Vec<String>, app: String) -> Answer<Vec<KeyEntry>> {
            self.signed_in()?;
            if accounts.len() > MAX_ACCOUNTS {
                return Err("at most 64 accounts".to_string());
            }
            let app = checked_name(&app)?;
            let firsts = AccountTable::with_service(KEY_ROOTS);
            let keys = AppKeyTable::with_service(KEY_ROOTS);
            accounts
                .into_iter()
                .map(|account| {
                    let id = checked_name(&account)?;
                    let first = firsts.get_index_pk().get(&id);
                    let key = keys.get_index_pk().get(&(id, app));
                    let state = match (&key, &first) {
                        (Some(_), _) => STATE_KEY,
                        (None, Some(_)) => STATE_FIRST_CONTACT,
                        (None, None) => without(id),
                    };
                    Ok(KeyEntry {
                        account,
                        state: state.to_string(),
                        kind: key.as_ref().map_or(0, |row| row.kind as u32),
                        key: key.map_or(String::new(), |row| psio::hex::to_hex_lower(&row.key)),
                        first_contact: first.map_or(String::new(), |row| {
                            psio::hex::to_hex_lower(&row.first_contact)
                        }),
                    })
                })
                .collect()
        }

        /// THE ASKING ACCOUNT'S OWN published keys, an app each, in the
        /// order of the apps' numbers: what its account panel lists and
        /// offers to remove. Nobody is told another account's list (one
        /// account's key for one app is asked with `keysOf`). At most 256.
        fn myAppKeys(&self) -> Answer<Vec<OwnKey>> {
            let Some(user) = self.user else {
                return Err(SIGN_IN.to_string());
            };
            let table = AppKeyTable::with_service(KEY_ROOTS);
            Ok(table
                .get_index_pk()
                .range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)))
                .take(MAX_OWN_KEYS)
                .map(|row| OwnKey {
                    app: if row.app.is_hashed() {
                        accounts::Wrapper::call()
                            .getAccount(row.app)
                            .map(|row| row.display_name())
                            .unwrap_or_default()
                    } else {
                        row.app.to_string()
                    },
                    kind: row.kind as u32,
                    key: psio::hex::to_hex_lower(&row.key),
                })
                .collect())
        }

        /// EVERY PUBLISHED KEY ROW OF THE ASKING ACCOUNT, without the
        /// keys: its own row if it has one (kind 3), its roots if it has
        /// set any (kind 4), then its key for each app (kind 1 or 2) in
        /// the order of the apps' numbers, at most 256 of them. `more`:
        /// it has more app keys than that. Nobody is told another
        /// account's list.
        ///
        /// What it reads: the account's row of `Account` and of `Roots`
        /// by their primary key (the account), and one range of
        /// `AppKey`'s primary key (the account, then the app), ONE ROW
        /// PAST what is listed, so that `more` is known and not guessed:
        /// at most 259 rows.
        fn myPublishedKeys(&self) -> Answer<OwnRows> {
            let Some(user) = self.user else {
                return Err(SIGN_IN.to_string());
            };
            let mut rows = Vec::new();
            if AccountTable::with_service(KEY_ROOTS)
                .get_index_pk()
                .get(&user)
                .is_some()
            {
                rows.push(OwnRow {
                    app: String::new(),
                    kind: key_roots::KIND_ACCOUNT as u32,
                });
            }
            if RootsTable::with_service(KEY_ROOTS)
                .get_index_pk()
                .get(&user)
                .is_some()
            {
                rows.push(OwnRow {
                    app: String::new(),
                    kind: key_roots::KIND_ROOTS as u32,
                });
            }
            let index = AppKeyTable::with_service(KEY_ROOTS).get_index_pk();
            let mut keys =
                index.range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)));
            rows.extend(keys.by_ref().take(MAX_OWN_KEYS).map(|row| OwnRow {
                app: row.app.to_string(),
                kind: row.kind as u32,
            }));
            Ok(OwnRows {
                rows,
                more: keys.next().is_some(),
            })
        }

        /// The pair an account had at `version`: the one it has now, or
        /// one that was replaced. None: it never had that version.
        fn rootAt(&self, account: String, version: u32) -> Answer<Option<Roots>> {
            self.signed_in()?;
            let id = checked_name(&account)?;
            if let Some(now) = self
                .entry(&RootsTable::with_service(KEY_ROOTS), account.clone(), id)
                .roots
            {
                if now.version == version {
                    return Ok(Some(now));
                }
            }
            Ok(HistoryTable::with_service(KEY_ROOTS)
                .get_index_pk()
                .get(&(id, version))
                .map(|row| Roots {
                    account,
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
