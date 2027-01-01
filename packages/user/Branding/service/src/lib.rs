#[psibase::service_tables]
mod tables {
    use async_graphql::SimpleObject;

    #[table(name = "NetworkNameTable")]
    #[derive(
        SimpleObject,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct NetworkName {
        pub name: String,
    }

    impl NetworkName {
        #[primary_key]
        fn by_key(&self) {}
    }

    /// THE LAST TIME THE NAME WAS EMITTED AS A MERKLE EVENT: how many
    /// times it has been (the event's serial), when, and under which
    /// producers. What `publishName` is judged by.
    #[table(name = "EmittedTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Emitted {
        pub serial: u32,
        /// The emitting block's time, seconds since 1970.
        pub time: i64,
        /// The chain's consensus state in that block.
        pub consensus: psibase::Checksum256,
    }

    impl Emitted {
        #[primary_key]
        fn by_key(&self) {}
    }

    /// THE NETWORK'S PROFILE, AS IT IS PROVEN: the content id of its
    /// profile document (a pjson document in the content store, `ipfs`;
    /// the id the IPFS tools give its bytes: one raw chunk, CIDv1,
    /// sha2-256; 36 bytes). No row: no profile. The id goes out with the
    /// name, in the name event: the document is then fetched from
    /// anywhere and checked against it.
    #[table(name = "ProfileTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Profile {
        pub id: Vec<u8>,
    }

    impl Profile {
        #[primary_key]
        fn by_key(&self) {}
    }

    impl Default for NetworkName {
        fn default() -> Self {
            NetworkName {
                name: String::from("psibase"),
            }
        }
    }
}

/// THE NAME AS ANOTHER CHAIN CAN BE SHOWN IT: the value of the merkle
/// event this service emits (emitter `branding`, key [`NAME_KEY`]). What
/// a relay on another chain stores of a channel to this chain: this
/// chain's own word for itself.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NameEvent {
    /// A count of these events on this chain, from 1: a higher one is
    /// later. What orders two of them, whatever blocks they are in.
    pub serial: u32,
    /// The emitting block's time, seconds since 1970, by this chain's
    /// own clock. SHOWN ("as of"), never used to decide anything.
    pub time: i64,
    /// The network's name: an account name.
    pub name: String,
    /// The content id of the network's profile document, 36 bytes (CIDv1,
    /// a raw leaf, sha2-256: `01 55 12 20` and the SHA-256 of the
    /// document); empty: it has none. The document is pjson, in the
    /// network's content store by that id; what it holds is a convention
    /// (`PROFILE.md`), not this service's to check.
    pub profile: Vec<u8>,
}

/// The most bytes a profile document has: one chunk, and small enough to
/// travel in an action and a plugin call.
pub const MAX_PROFILE: usize = 16 * 1024;

/// The most bytes a network's logo has.
pub const MAX_LOGO: usize = 32 * 1024;

/// Where the profile document and the logo are in the `branding`
/// account's files in the content store. (Each is found by its id; the
/// path is what keeps it stored.)
pub const PROFILE_PATH: &str = "network_profile";
pub const LOGO_PATH: &str = "network_logo";

/// Whether these bytes begin as a PNG, a JPEG or a WebP image does.
pub fn is_image(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [0x89, b'P', b'N', b'G', ..]
            | [0xff, 0xd8, 0xff, ..]
            | [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..
            ]
    )
}

/// The key of the name event: the four bytes `name`.
pub const NAME_KEY: &[u8] = b"name";

/// How long the name event's proof is kept: the most the merkle service
/// keeps one.
pub const NAME_DAYS: u16 = 30;

/// How long after an emission anyone may ask for another, in seconds: a
/// week. With proofs kept 30 days, four are live at any time.
pub const REPUBLISH_AFTER: i64 = 7 * 86_400;

#[psibase::service(name = "branding", tables = "tables", query = "Query")]
mod service {
    use crate::tables::*;
    use async_graphql::Object;
    use psibase::services::auth_delegate::Wrapper as AuthDelegate;
    use psibase::services::http_server::Wrapper as HttpServer;
    use psibase::*;

    /// Sets the network name for the current network.
    ///
    /// The specified name must be a valid account name. It must either not
    /// yet exist as an account, or exist but be owned by the "branding"
    /// account (using auth-delegate).
    ///
    /// The new name's subdomain is redirected to the network's front page
    /// by the http service's own redirect (path and query kept). On the
    /// base system the front page is the dock, `home`, where the network's
    /// bare name leads as well (`FRONT_PAGE_DEFAULT`): a visitor who opens
    /// `<name>.<network>` ends at `home.<network>`, and the address bar
    /// says so. If a previous network name was set, that name's subdomain
    /// is redirected to the new one.
    ///
    /// A network that chose another front page (`setFrontPage`) still has
    /// its name's host led to `home`: the http service has no call that
    /// answers the choice.
    #[action]
    #[allow(non_snake_case)]
    fn setNetworkName(name: String) {
        assert_eq!(
            get_sender(),
            SERVICE,
            "Only the 'branding' account is authorized to set network branding",
        );

        let account = AccountNumber::from_exact(name.as_str()).expect("Network name invalid");

        assert!(psibase::is_account_name(&name), "Network name invalid");
        let mode = services::accounts::NewAccountMode::MatchExisting;
        if account.is_hashed() {
            AuthDelegate::call().newNamed(name.clone(), SERVICE, mode);
        } else {
            AuthDelegate::call().newAccount(account, SERVICE, mode);
        }
        // (Written over whatever the name's host had: a name the network
        // had before was redirected to the name that replaced it.)
        HttpServer::call_as(account)
            .setRedirect(psibase::services::http_server::FRONT_PAGE_DEFAULT);

        let table = NetworkNameTable::new();
        if let Some(prev) = table.get_index_pk().get(&()) {
            let prev_account = AccountNumber::from_exact(prev.name.as_str()).unwrap();
            if prev_account != account {
                HttpServer::call_as(prev_account).setRedirect(account);
            }
        }

        table.put(&NetworkName { name: name.clone() }).unwrap();

        // THE NAME, PROVABLE TO OTHER CHAINS: a merkle event.
        emit_name(&name);

        Wrapper::emit().history().networkNameChanged(name);
    }

    /// Stores one chunk in the content store under this account's files
    /// at `path`, in the objective tier (the replicated tier is not yet a
    /// place that is certain to be kept), and answers its content id. The
    /// storage is the transaction's payer's, by the content store's rule.
    fn stored(path: &str, content: Vec<u8>) -> ipfs_core::Cid {
        let id = ipfs_core::Cid::of_chunk(&content);
        ipfs::Wrapper::call().putChunks(
            vec![ipfs::ChunkIn {
                hash: id.digest.into(),
                data: content,
            }],
            0,
        );
        ipfs::Wrapper::call().setPath(path.to_string(), id.to_string());
        id
    }

    /// The document as the network's profile: checked, stored, recorded,
    /// and emitted with the name.
    fn profile_is(document: Vec<u8>) {
        assert_eq!(
            get_sender(),
            SERVICE,
            "Only the 'branding' account is authorized to set network branding"
        );
        if document.is_empty() || document.len() > crate::MAX_PROFILE {
            abort_message("a network's profile is a document of at most 16 KiB");
        }
        if psio::pjson::validate(&document).is_err() {
            abort_message("a network's profile is a pjson document");
        }
        let table = ProfileTable::new();
        let id = ipfs_core::Cid::of_chunk(&document).to_bytes().to_vec();
        if table
            .get_index_pk()
            .get(&())
            .is_some_and(|held| held.id == id)
        {
            return;
        }
        stored(crate::PROFILE_PATH, document);
        table.put(&Profile { id }).unwrap();
        let name = NetworkNameTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
            .name;
        emit_name(&name);
    }

    /// SETS THE NETWORK'S PROFILE: one pjson document of at most 16 KiB,
    /// which says whatever the network says of itself (`PROFILE.md` has
    /// the members pages read: `name`, `description`, `icon`, `about`,
    /// `links`; anything else is kept and ignored). Only the `branding`
    /// account. The document is stored in the content store (`ipfs`)
    /// under this account's files; the chain keeps its content id, and a
    /// change is emitted at once with the name, as a new name event, so
    /// that another chain can be shown a proof of which document it is.
    /// The same document again emits nothing.
    #[action]
    #[allow(non_snake_case)]
    fn setProfile(document: Vec<u8>) {
        profile_is(document);
    }

    /// As `setProfile`, from the document as JSON text: it is turned into
    /// pjson here. For a person or a script, which write JSON.
    #[action]
    #[allow(non_snake_case)]
    fn setProfileJson(text: String) {
        let Ok(document) = psio::pjson_json::from_json(&text) else {
            abort_message("that is not JSON text");
        };
        profile_is(document);
    }

    /// Removes the network's profile: the document leaves this account's
    /// files in the content store. Only the `branding` account. Emitted
    /// at once with the name; with no profile set it does nothing.
    #[action]
    #[allow(non_snake_case)]
    fn removeProfile() {
        assert_eq!(
            get_sender(),
            SERVICE,
            "Only the 'branding' account is authorized to set network branding"
        );
        let table = ProfileTable::new();
        if table.get_index_pk().get(&()).is_none() {
            return;
        }
        ipfs::Wrapper::call().unpin(crate::PROFILE_PATH.to_string());
        table.erase(&());
        let name = NetworkNameTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
            .name;
        emit_name(&name);
    }

    /// STORES AN IMAGE FOR THE NETWORK'S LOGO and answers its content id
    /// in text (`bafkrei…`): a PNG, JPEG or WebP image (told by its first
    /// bytes) of at most 32 KiB, kept in the content store under this
    /// account's files. Only the `branding` account. A CONVENIENCE: it
    /// proves nothing by itself. The logo other chains are shown is the
    /// one the profile document names (`icon`: this id).
    #[action]
    #[allow(non_snake_case)]
    fn setLogo(content: Vec<u8>) -> String {
        assert_eq!(
            get_sender(),
            SERVICE,
            "Only the 'branding' account is authorized to set network branding"
        );
        if content.is_empty() || content.len() > crate::MAX_LOGO {
            abort_message("a network's logo is at most 32 KiB");
        }
        if !crate::is_image(&content) {
            abort_message("a network's logo is a PNG, JPEG or WebP image");
        }
        stored(crate::LOGO_PATH, content).to_string()
    }

    fn status() -> StatusRow {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap()
    }

    /// The hash of the consensus now in force: its producers and their
    /// keys. The block header's own hash of it is written when the block
    /// ends, so it is taken here from the status row's consensus.
    fn consensus_now(status: &StatusRow) -> Checksum256 {
        sha256(&psio::to_pssz(&status.consensus.current))
    }

    /// Emits the name and the profile's id as a merkle event (emitter
    /// this service, key `name`, value `NameEvent`), and writes down that
    /// it did. Nothing here depends on what the emission answers.
    fn emit_name(name: &str) {
        let table = EmittedTable::new();
        let serial = table.get_index_pk().get(&()).map_or(0, |row| row.serial) + 1;
        let status = status();
        let time = psibase::seconds_of(status.current.time).ticks();
        let profile = ProfileTable::read()
            .get_index_pk()
            .get(&())
            .map(|profile| profile.id)
            .unwrap_or_default();
        services::merkle::Wrapper::call().emit(
            0,
            crate::NAME_KEY.to_vec(),
            psio::to_pssz(&crate::NameEvent {
                serial,
                time,
                name: name.to_string(),
                profile,
            }),
            crate::NAME_DAYS,
        );
        table
            .put(&Emitted {
                serial,
                time,
                consensus: consensus_now(&status),
            })
            .unwrap();
    }

    /// EMITS THE NETWORK'S NAME AGAIN as a merkle event, so that another
    /// chain can be shown a proof of it: a proof is kept 30 days at
    /// most. Anyone may call, BUT ONLY WHEN one of these is so:
    ///
    /// - the name has never been emitted;
    /// - the last emission is at least seven days old, by this chain's
    ///   block time;
    /// - this chain's producers have changed since the last emission, and
    ///   no change is under way. (A chain that registers this one after a
    ///   change of producers can prove only what was emitted under the
    ///   producers it starts from.)
    ///
    /// Otherwise it is refused: a merkle event is one of few a block may
    /// hold, and is not for anyone to spend at will.
    #[action]
    #[allow(non_snake_case)]
    fn publishName() {
        let status = status();
        if let Some(last) = EmittedTable::read().get_index_pk().get(&()) {
            let now = psibase::seconds_of(status.current.time).ticks();
            let old = now >= last.time + crate::REPUBLISH_AFTER;
            let changed =
                status.consensus.next.is_none() && consensus_now(&status) != last.consensus;
            if !old && !changed {
                abort_message("the name was emitted less than seven days ago, and the producers have not changed since");
            }
        }
        let name = NetworkNameTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
            .name;
        emit_name(&name);
    }

    #[event(history)]
    pub fn networkNameChanged(name: String) {}

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        /// The content id of the network's profile document, in text
        /// (`bafkrei…`): the document is `ipfs.<this network>/ipfs/<id>`.
        /// Null: it has none.
        async fn network_profile(&self) -> Option<String> {
            ProfileTable::read()
                .get_index_pk()
                .get(&())
                .and_then(|profile| ipfs_core::Cid::from_bytes(&profile.id))
                .map(|id| id.to_string())
        }

        async fn network_name(&self) -> String {
            let curr_val = NetworkNameTable::read().get_index_pk().get(&());
            curr_val.unwrap_or_default().name
        }

        /// Where the network's logo is served on this service's own site
        /// (`/network_logo`); EMPTY: the network has none. A page asks
        /// this before it asks for the logo: most networks have none, and
        /// the logo's address then answers "not found", which every page
        /// that shows the network's name logged as an error on every load
        /// (seen 2026-12-10). The logo is a file of this account's site
        /// (the plugin's `set_logo`), so whether there is one is read
        /// from the site's rows.
        async fn logo(&self) -> String {
            let path = "/network_logo";
            match psibase::services::sites::Wrapper::call()
                .getProps(SERVICE, path.to_string().into())
            {
                Some(_) => path.to_string(),
                None => String::new(),
            }
        }
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
    }
}

#[cfg(test)]
mod tests;
