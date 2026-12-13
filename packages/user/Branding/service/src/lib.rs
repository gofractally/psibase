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

    /// THE NETWORK'S PROFILE, AS IT IS PROVEN: the content id of its
    /// profile document (a pjson document in the content store, `ipfs`;
    /// the id the IPFS tools give its bytes: one raw chunk, CIDv1,
    /// sha2-256; 36 bytes). No row: no profile. The id goes out with the
    /// name, in the name event: the document is then fetched from
    /// anywhere and checked against it.
    #[table(name = "ProfileTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
/// THE LOGO IS THIS ONE FILE of the `branding` account's own files in the
/// file store (gofractally/psibase#2524): `setLogo` writes it, `removeLogo`
/// takes it out, and `/network_logo` on this service's host answers with it
/// where its bytes are an image. Nothing of it is kept anywhere else.
pub const LOGO_PATH: &str = "network_logo";
/// The logo's address on this service's host: what every page asks for,
/// through its own host (`/proxy/branding/network_logo`).
pub const LOGO_ADDRESS: &str = "/network_logo";

/// What these bytes are, by their first bytes: `image/png`, `image/jpeg`
/// or `image/webp`; none for anything else (SVG, HTML and GIF among them).
/// Nothing is decoded: the logo is only ever sent as an image, never as a
/// document, so what follows the first bytes cannot act.
pub fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Whether these bytes begin as a PNG, a JPEG or a WebP image does.
pub fn is_image(bytes: &[u8]) -> bool {
    image_kind(bytes).is_some()
}

/// Why these bytes are not stored as the network's logo, in plain words;
/// none: they are one. (The same words the action refuses with, so that a
/// plugin can say them before anything is sent.)
pub fn logo_refusal(bytes: &[u8]) -> Option<&'static str> {
    if !is_image(bytes) {
        Some("a network's logo is a PNG, JPEG or WebP image")
    } else if bytes.len() > MAX_LOGO {
        Some("a network's logo is at most 32 KiB")
    } else {
        None
    }
}

#[test]
fn an_image_is_told_by_its_first_bytes() {
    assert_eq!(image_kind(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("image/png"));
    assert_eq!(image_kind(b"\xff\xd8\xff\xe0\0\x10JFIF"), Some("image/jpeg"));
    assert_eq!(image_kind(b"RIFF\x24\0\0\0WEBPVP8 "), Some("image/webp"));
    for not in [&b""[..], b"GIF89a", b"<svg xmlns=\"http://www.w3.org/2000/svg\">", b"<!doctype html>", b"RIFF\x24\0\0\0WAVE", b"\x89PNG", b"hello"] {
        assert_eq!(image_kind(not), None, "{not:?}");
        assert!(logo_refusal(not).unwrap().contains("PNG, JPEG or WebP"));
    }
    assert_eq!(logo_refusal(b"\x89PNG\r\n\x1a\n"), None);
    assert!(logo_refusal(&[b"\x89PNG\r\n\x1a\n".to_vec(), vec![0; MAX_LOGO]].concat()).unwrap().contains("at most 32 KiB"));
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
    // (The one thing still asked of `sites`: that the host named after the
    // network answers with `www`'s pages, in `setNetworkName`. Nothing of
    // this account is kept there.)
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

    /// Stores one chunk in the content store under this account's files
    /// at `path`, in the objective tier (the replicated tier is not yet a
    /// place that is certain to be kept), and answers its content id. The
    /// storage is the transaction's payer's, by the content store's rule.
    fn stored(path: &str, content: Vec<u8>) -> ipfs_core::Cid {
        let id = ipfs_core::Cid::of_chunk(&content);
        ipfs::Wrapper::call().putChunks(vec![ipfs::ChunkIn { hash: id.digest, data: content }], 0);
        ipfs::Wrapper::call().setPath(path.to_string(), id.to_string());
        id
    }

    /// The document as the network's profile: checked, stored, recorded,
    /// and emitted with the name.
    fn profile_is(document: Vec<u8>) {
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        if document.is_empty() || document.len() > crate::MAX_PROFILE {
            abort_message("a network's profile is a document of at most 16 KiB");
        }
        if psio::pjson::validate(&document).is_err() {
            abort_message("a network's profile is a pjson document");
        }
        let table = ProfileTable::new();
        let id = ipfs_core::Cid::of_chunk(&document).to_bytes().to_vec();
        if table.get_index_pk().get(&()).is_some_and(|held| held.id == id) {
            return;
        }
        stored(crate::PROFILE_PATH, document);
        table.put(&Profile { id }).unwrap();
        let name = NetworkNameTable::read().get_index_pk().get(&()).unwrap_or_default().name;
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
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        let table = ProfileTable::new();
        if table.get_index_pk().get(&()).is_none() {
            return;
        }
        ipfs::Wrapper::call().unpin(crate::PROFILE_PATH.to_string());
        table.erase(&());
        let name = NetworkNameTable::read().get_index_pk().get(&()).unwrap_or_default().name;
        emit_name(&name);
    }

    /// SETS THE NETWORK'S LOGO and answers its content id in text
    /// (`bafkrei…`): a PNG, JPEG or WebP image (told by its first bytes;
    /// an SVG is not one) of at most 32 KiB. Only the `branding` account.
    ///
    /// The image becomes the file `network_logo` of this account's own
    /// files in the file store, in place of what was there; this service
    /// keeps no row for it. Pages show it from `/network_logo` on this
    /// service's host, which answers with that file as an image and as
    /// nothing else. The storage is the transaction's payer's, by the
    /// file store's rule.
    ///
    /// It proves nothing to another chain by itself: the logo other
    /// chains are shown is the one the profile document names (`icon`:
    /// this id).
    #[action]
    #[allow(non_snake_case)]
    fn setLogo(content: Vec<u8>) -> String {
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        if let Some(why) = crate::logo_refusal(&content) {
            abort_message(why);
        }
        // (Whatever is at the path, a folder put there by hand among it, is replaced.)
        stored(crate::LOGO_PATH, content).to_string()
    }

    /// Removes the network's logo: the file leaves this account's files
    /// in the file store (whatever is at the logo's path does). Only the
    /// `branding` account. With nothing at that path the file store
    /// refuses, in its own words ("nothing is at that path").
    #[action]
    #[allow(non_snake_case)]
    fn removeLogo() {
        assert_eq!(get_sender(), SERVICE, "Only the 'branding' account is authorized to set network branding");
        ipfs::Wrapper::call().unpin(crate::LOGO_PATH.to_string());
    }

    /// THE LOGO AS IT IS SERVED: its kind (`image/png`, ...), its bytes and
    /// the file's content id as the file store tags it (`"<id>"`). None:
    /// this account has no file at the logo's path, or what is there is
    /// not a logo.
    ///
    /// The file is this account's, and the account can put anything at
    /// that path with the file store's own actions. So what is there is
    /// looked at each time it is read, and it is the logo ONLY where its
    /// first bytes are a PNG's, a JPEG's or a WebP's and it is at most
    /// 32 KiB.
    ///
    /// Read through the file store's own door for a folder of an account's
    /// files (`ipfs+1`'s `serveSite`; a service does not read another
    /// service's rows): the folder is this account's top folder, the path
    /// the one file. Of its reply only a plain `200` with a body is taken:
    /// a file of more than one chunk (its reply names rows and has no
    /// bytes), a file stored compressed, a redirect (a folder of that
    /// name), an index page and its "not found" are all "no logo". Nothing
    /// of the store's reply but the bytes and the file's id is passed on.
    fn logo_file(host: &str) -> Option<(&'static str, Vec<u8>, String)> {
        // (Asked for as a client that takes Brotli: a file stored compressed
        // is then sent as it is stored and SAYS so, and is refused below.
        // Nothing is decoded for a logo.)
        let asked = HttpRequest {
            host: host.to_string(),
            method: "GET".into(),
            target: crate::LOGO_ADDRESS.into(),
            contentType: String::new(),
            headers: vec![HttpHeader::new("Accept-Encoding", "br")],
            body: Vec::new().into(),
        };
        let reply = psibase::services::r_ipfs::Wrapper::call().serveSite(SERVICE, String::new(), asked)?;
        let sent_as = |name: &str| reply.headers.iter().find(|h| h.matches(name)).map(|h| h.value.to_string_lossy().to_string());
        if reply.status != 200 || sent_as(psibase::SEND_ROWS_HEADER).is_some() || sent_as("Content-Encoding").is_some() || reply.body.len() > crate::MAX_LOGO {
            return None;
        }
        let tag = sent_as("ETag")?;
        let kind = crate::image_kind(&reply.body)?;
        Some((kind, reply.body.to_vec(), tag))
    }

    /// `GET /network_logo` (and `HEAD`): the logo, in a reply made here,
    /// whole. It is shown on every page of every app, asked for through
    /// each app's own host (`/proxy/branding/network_logo`: the reply is
    /// then of THAT app's origin), so it is sent as an image and can be
    /// nothing else:
    ///
    ///     Content-Type: image/png | image/jpeg | image/webp   (from the bytes)
    ///     X-Content-Type-Options: nosniff                      (and read as nothing else)
    ///     Content-Security-Policy: sandbox; default-src 'none' (opened by itself: a document that can do nothing)
    ///     Cache-Control: no-cache                              (asked about each time; 304 where it is the same)
    ///     ETag: "<the file's content id>"
    ///
    /// No `Set-Cookie`, no `Location`, no `Access-Control-Allow-Origin`.
    /// No logo, or another method: `404`, as text. None: the path is not
    /// the logo's.
    fn serve_logo(request: &HttpRequest) -> Option<HttpReply> {
        if request.path() != crate::LOGO_ADDRESS {
            return None;
        }
        let common = || vec![HttpHeader::new("X-Content-Type-Options", "nosniff"), HttpHeader::new("Cache-Control", "no-cache")];
        let not_found = || HttpReply { status: 404, contentType: "text/plain".into(), body: b"Not found".to_vec().into(), headers: common() };
        if request.method != "GET" && request.method != "HEAD" {
            return Some(not_found());
        }
        let Some((kind, bytes, tag)) = logo_file(&request.host) else {
            return Some(not_found());
        };
        let mut headers = common();
        headers.push(HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"));
        headers.push(HttpHeader::new("ETag", &tag));
        // The browser's copy is this one: no bytes again.
        if request.get_header("if-none-match").is_some_and(|held| held.split(',').any(|one| one.trim() == tag)) {
            return Some(HttpReply { status: 304, contentType: String::new(), body: Vec::new().into(), headers });
        }
        let body = if request.method == "HEAD" { Vec::new() } else { bytes };
        Some(HttpReply { status: 200, contentType: kind.into(), body: body.into(), headers })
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

    /// Emits the name and the profile's id as a merkle event (emitter
    /// this service, key `name`, value `NameEvent`), and writes down that
    /// it did. Nothing here depends on what the emission answers.
    fn emit_name(name: &str) {
        let table = EmittedTable::new();
        let serial = table.get_index_pk().get(&()).map_or(0, |row| row.serial) + 1;
        let status = status();
        let time = status.current.time.floor::<psio::time::Seconds>().ticks();
        let profile = ProfileTable::read().get_index_pk().get(&()).map(|profile| profile.id).unwrap_or_default();
        services::merkle::Wrapper::call().emit(0, crate::NAME_KEY.to_vec(), psio::to_pssz(&crate::NameEvent { serial, time, name: name.to_string(), profile }), crate::NAME_DAYS);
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
        /// The content id of the network's profile document, in text
        /// (`bafkrei…`): the document is `ipfs.<this network>/ipfs/<id>`.
        /// Null: it has none.
        async fn network_profile(&self) -> Option<String> {
            ProfileTable::read().get_index_pk().get(&()).and_then(|profile| ipfs_core::Cid::from_bytes(&profile.id)).map(|id| id.to_string())
        }

        async fn network_name(&self) -> String {
            let curr_val = NetworkNameTable::read().get_index_pk().get(&());
            curr_val.unwrap_or_default().name
        }

        /// Where the network's logo is served on this service's host
        /// (`/network_logo`); EMPTY: the network has none. A page asks
        /// this before it asks for the logo: most networks have none, and
        /// the logo's address then answers "not found", which every page
        /// that shows the network's name logged as an error on every load
        /// (seen 2026-12-10). The logo is a file of this account's own
        /// files in the file store; "it has one" is said only where that
        /// file is an image, so this and the address never disagree.
        async fn logo(&self) -> String {
            match logo_file("") {
                Some(_) => crate::LOGO_ADDRESS.to_string(),
                None => String::new(),
            }
        }

        /// The content id of the logo's file, in text (`bafkrei…`); null:
        /// the network has no logo. It changes when the logo does: a page
        /// asks for `/network_logo?v=<id>` to show the one that is set now.
        async fn logo_id(&self) -> Option<String> {
            logo_file("").map(|(_, _, tag)| tag.trim_matches('"').to_string())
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
        // The package's one site file, the plugin, is in the folder `site`
        // of this account's files in the file store. The logo is answered
        // here, before the site is asked: no file of the site is at its path.
        None.or_else(|| serve_graphql(&request, Query)).or_else(|| serve_logo(&request)).or_else(|| serve_site(&request, "site"))
    }
}

#[cfg(test)]
mod tests;
