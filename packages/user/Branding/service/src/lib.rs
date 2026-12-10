#[psibase::service_tables]
mod tables {
    use async_graphql::SimpleObject;

    #[table(name = "NetworkNameTable")]
    #[derive(SimpleObject, Debug, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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

    /// A SHORT DESCRIPTION OF THE NETWORK, in its own words: plain text,
    /// at most [`crate::MAX_DESCRIPTION`] characters. No row: none, which
    /// is the empty text. It goes out with the name, in the name event.
    #[table(name = "DescriptionTable", index = 2)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Description {
        pub description: String,
    }

    impl Description {
        #[primary_key]
        fn by_key(&self) {}
    }

    /// THE NETWORK'S LOGO, AS IT IS PROVEN: the SHA-256 of the image this
    /// service stored at `/network_logo` on its own site. No row: no logo.
    /// It goes out with the name, in the name event, so that whoever
    /// fetches the image elsewhere can check it.
    #[table(name = "LogoTable", index = 3)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Logo {
        pub hash: psibase::Checksum256,
    }

    impl Logo {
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
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct NameEvent {
    /// A count of these events on this chain, from 1: a higher one is
    /// later. What orders two of them, whatever blocks they are in.
    pub serial: u32,
    /// The emitting block's time, seconds since 1970, by this chain's
    /// own clock. SHOWN ("as of"), never used to decide anything.
    pub time: i64,
    /// The network's name: an account name.
    pub name: String,
    /// What the network says of itself: plain text, at most
    /// [`MAX_DESCRIPTION`] characters; empty: nothing.
    pub description: String,
    /// The SHA-256 of the network's logo (the image at `/network_logo` on
    /// the `branding` site); none: it has no logo.
    pub logo: Option<psibase::Checksum256>,
}

/// The most bytes a network's logo has.
pub const MAX_LOGO: usize = 32 * 1024;

/// Where the logo is served, on the `branding` account's site.
pub const LOGO_PATH: &str = "/network_logo";

/// The most characters a network's description has.
pub const MAX_DESCRIPTION: usize = 80;

/// Whether `text` may be a network's description: at most
/// [`MAX_DESCRIPTION`] characters, none of them a control character (one
/// line of plain text).
pub fn is_description(text: &str) -> bool {
    text.chars().count() <= MAX_DESCRIPTION && !text.chars().any(char::is_control)
}

/// The key of the name event: the four bytes `name`.
pub const NAME_KEY: &[u8] = b"name";

/// How long the name event's proof is kept: the most the merkle service
/// keeps one.
pub const NAME_DAYS: u16 = 30;

/// How long after an emission anyone may ask for another, in seconds: a
/// week. With proofs kept 30 days, four are live at any time.
pub const REPUBLISH_AFTER: i64 = 7 * 86_400;

#[psibase::service(name = "branding", tables = "tables")]
mod service {
    use crate::tables::*;
    use async_graphql::Object;
    use psibase::services::auth_delegate::Wrapper as AuthDelegate;
    use psibase::services::http_server::Wrapper as HttpServer;
    use psibase::services::sites::Wrapper as Sites;
    use psibase::*;

    /// Sets the network name for the current network.
    ///
    /// The specified name must be a valid account name. It must either not
    /// yet exist as an account, or exist but be owned by the "branding"
    /// account (using auth-delegate).
    ///
    /// The new name's subdomain reverse-proxies `www`, the network's home.
    /// If a previous network name was set, that name's subdomain is
    /// redirected to the new one.
    #[action]
    #[allow(non_snake_case)]
    fn setNetworkName(name: String) {
        assert_eq!(
            get_sender(),
            SERVICE,
            "Only the 'branding' account is authorized to set network branding",
        );

        let account = AccountNumber::from_exact(name.as_str()).expect("Network name invalid");

        let created = AuthDelegate::call().newAccount(
            account,
            SERVICE,
            services::accounts::NewAccountMode::MatchExisting,
        );
        if !created {
            HttpServer::call_as(account).clearRedirect();
        }
        Sites::call_as(account).setProxy(account!("www"));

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

    /// Sets what the network says of itself, shown beside its name
    /// wherever the name is: one line of plain text, at most 80
    /// characters; empty removes it. Only the `branding` account. A
    /// change is emitted at once with the name, as a new name event, so
    /// that another chain can be shown a proof of it.
    #[action]
    #[allow(non_snake_case)]
    fn setDescription(description: String) {
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        if !crate::is_description(&description) {
            abort_message("a network's description is one line of plain text, at most 80 characters");
        }
        let table = DescriptionTable::new();
        if table.get_index_pk().get(&()).unwrap_or_default().description == description {
            return;
        }
        match description.is_empty() {
            true => table.erase(&()),
            false => table.put(&Description { description }).unwrap(),
        }
        let name = NetworkNameTable::read().get_index_pk().get(&()).unwrap_or_default().name;
        emit_name(&name);
    }

    /// Sets the network's logo: a PNG, JPEG or WebP image of at most 32
    /// KiB, stored at `/network_logo` on this account's site. Only the
    /// `branding` account. Its SHA-256 is kept and is emitted at once
    /// with the name, as a new name event, so that another chain can be
    /// shown a proof of which image it is. The same image again emits
    /// nothing.
    #[action]
    #[allow(non_snake_case)]
    fn setLogo(contentType: String, content: Vec<u8>) {
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        use psibase::image_content_type as image;
        let kind = image::parse(&contentType).filter(|kind| [image::PNG, image::JPEG, image::WEBP].contains(kind)).and_then(image::mime);
        let Some(kind) = kind else {
            abort_message("a network's logo is a PNG, JPEG or WebP image");
        };
        if content.is_empty() || content.len() > crate::MAX_LOGO {
            abort_message("a network's logo is at most 32 KiB");
        }
        let hash = sha256(&content);
        Sites::call().storeSys(crate::LOGO_PATH.to_string().into(), kind.to_string(), None, content.into());
        let table = LogoTable::new();
        if table.get_index_pk().get(&()).is_some_and(|held| held.hash == hash) {
            return;
        }
        table.put(&Logo { hash }).unwrap();
        let name = NetworkNameTable::read().get_index_pk().get(&()).unwrap_or_default().name;
        emit_name(&name);
    }

    /// Removes the network's logo. Only the `branding` account. Emitted
    /// at once with the name; with no logo set it does nothing.
    #[action]
    #[allow(non_snake_case)]
    fn removeLogo() {
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        let table = LogoTable::new();
        if table.get_index_pk().get(&()).is_none() {
            return;
        }
        Sites::call().remove(crate::LOGO_PATH.to_string().into());
        table.erase(&());
        let name = NetworkNameTable::read().get_index_pk().get(&()).unwrap_or_default().name;
        emit_name(&name);
    }

    fn status() -> StatusRow {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key()).unwrap().unwrap()
    }

    /// The hash of the consensus now in force: its producers and their
    /// keys. The block header's own hash of it is written when the block
    /// ends, so it is taken here from the status row's consensus.
    fn consensus_now(status: &StatusRow) -> Checksum256 {
        sha256(&psio::to_pssz(&status.consensus.current))
    }

    /// Emits the name and the description as a merkle event (emitter
    /// this service, key `name`, value `NameEvent`), and writes down that
    /// it did. Nothing here depends on what the emission answers.
    fn emit_name(name: &str) {
        let table = EmittedTable::new();
        let serial = table.get_index_pk().get(&()).map_or(0, |row| row.serial) + 1;
        let status = status();
        let time = status.current.time.floor::<psio::time::Seconds>().ticks();
        let description = DescriptionTable::read().get_index_pk().get(&()).unwrap_or_default().description;
        services::merkle::Wrapper::call().emit(0, crate::NAME_KEY.to_vec(), psio::to_pssz(&crate::NameEvent { serial, time, name: name.to_string(), description, logo: LogoTable::read().get_index_pk().get(&()).map(|logo| logo.hash) }), crate::NAME_DAYS);
        table.put(&Emitted { serial, time, consensus: consensus_now(&status) }).unwrap();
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
            let now = status.current.time.floor::<psio::time::Seconds>().ticks();
            let old = now >= last.time + crate::REPUBLISH_AFTER;
            let changed = status.consensus.next.is_none() && consensus_now(&status) != last.consensus;
            if !old && !changed {
                abort_message("the name was emitted less than seven days ago, and the producers have not changed since");
            }
        }
        let name = NetworkNameTable::read().get_index_pk().get(&()).unwrap_or_default().name;
        emit_name(&name);
    }

    #[event(history)]
    pub fn networkNameChanged(name: String) {}

    struct Query;

    #[Object]
    impl Query {
        /// The SHA-256 of the network's logo (hex), the image at
        /// `/network_logo` on this site; null: it has none.
        async fn network_logo(&self) -> Option<String> {
            LogoTable::read().get_index_pk().get(&()).map(|logo| logo.hash.iter().map(|b| format!("{b:02x}")).collect())
        }

        /// What the network says of itself; empty: nothing.
        async fn network_description(&self) -> String {
            DescriptionTable::read().get_index_pk().get(&()).unwrap_or_default().description
        }

        async fn network_name(&self) -> String {
            let curr_val = NetworkNameTable::read().get_index_pk().get(&());
            curr_val.unwrap_or_default().name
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
