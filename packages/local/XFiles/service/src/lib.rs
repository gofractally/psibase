//! `x-files`: A HOST'S STORE OF PEOPLE'S FILES (`../../XFILES.md` is the
//! contract; `xfiles_wire` is every record and every signed byte).
//!
//! Node-local: nothing here is chain state. It holds, for each (account,
//! app): the blocks the account stored (opaque bytes by content id; a
//! block's bytes are one plain file in the node's file store, kept once
//! however many accounts store it), the account's latest signed root
//! with this host's counter-signature, and what the account uses.
//!
//! WHO ASKS is proven by the account's signing key IN THE APP (key
//! roots): a session statement naming this host and this domain, in
//! answer to a nonce this node issued. No cookie is read, no login token
//! of the node's, no account-key signature. THE CHAIN IS READ AT THE HEAD
//! BLOCK, by this node, each time (the account's roots, this host's own
//! row): never from a copy, and not at all when the head is older than
//! `MAX_LAG_MS`.
#![allow(non_snake_case)]

use psibase::{AccountNumber, Checksum256};

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// Which account this node is, and the key it signs with. Set by the
    /// node's administrator (`POST /config`); the secret is made here
    /// once and never leaves the node.
    #[table(name = "ConfigTable", index = 0, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Config {
        pub account: AccountNumber,
        pub secret: Vec<u8>,
        /// The most bytes one (account, app) may store here.
        pub quota: u64,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A nonce this node issued in a challenge's answer: good for one
    /// session statement until `exp_ms`.
    #[table(name = "NonceTable", index = 1, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Nonce {
        /// sha256 of the 16 bytes.
        #[primary_key]
        pub id: Checksum256,
        pub exp_ms: u64,
    }

    #[table(name = "SessionTable", index = 2, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Session {
        /// sha256 of the token: the token itself is not kept.
        #[primary_key]
        pub id: Checksum256,
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub exp_ms: u64,
    }

    /// A block an account keeps here, in an app.
    #[table(name = "PinTable", index = 3, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Pin {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub digest: Checksum256,
        pub codec: u8,
        pub size: u32,
    }
    impl Pin {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber, Checksum256) {
            (self.account, self.app, self.digest.clone())
        }
    }

    /// How many pins a stored block has. The file goes with the last.
    #[table(name = "BlockTable", index = 4, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Stored {
        #[primary_key]
        pub digest: Checksum256,
        pub pins: u32,
        pub size: u32,
    }

    /// What an account keeps and uses here, in an app.
    #[table(name = "UsageTable", index = 5, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Usage {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub bytes: u64,
        pub blocks: u32,
        /// Year * 100 + month (UTC) of the counters below.
        pub period: u32,
        pub bytes_in: u64,
        pub bytes_out: u64,
        pub requests: u64,
        /// Byte-milliseconds stored in `period`, up to `at_ms`.
        pub byte_ms: u128,
        pub at_ms: u64,
    }
    impl Usage {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }

    /// The last root update this node took from an account, in an app:
    /// the packed `xfiles_wire::RootAck` (both signatures). WHAT RECEIPTS
    /// WILL NEED IS ALREADY HERE: the sequence, the chain to the update
    /// before, the account's signature, the host's, the bytes and the time.
    #[table(name = "RootTable", index = 6, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RootRow {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub sequence: u64,
        pub ack: Vec<u8>,
    }
    impl RootRow {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }
}

/// The quota an account has where the node's owner set none: 1 GiB.
pub const DEFAULT_QUOTA: u64 = 1 << 30;
/// The most sessions and nonces kept; the expired go first.
pub const MAX_NONCES: usize = 10_000;

#[cfg(all(test, target_family = "wasm"))]
mod tests;

mod files {
    //! The node's file store, as this service uses it. "b" + the digest in
    //! hex is a block; "p" + the same is one being written.
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn fileAppend(name: *const u8, name_len: u32, data: *const u8, data_len: u32) -> i32;
        fn fileCommit(pending: *const u8, pending_len: u32, name: *const u8, name_len: u32) -> i32;
        fn fileRemove(name: *const u8, name_len: u32, pending: u32) -> i32;
        fn fileSize(name: *const u8, name_len: u32, pending: u32) -> u32;
    }

    pub fn name(kind: char, digest: &[u8; 32]) -> String {
        format!("{kind}{}", xfiles_wire::hex(digest))
    }

    pub fn size(name: &str) -> Option<u64> {
        let n = unsafe { fileSize(name.as_ptr(), name.len() as u32, 0) };
        if n == u32::MAX {
            return None;
        }
        let bytes = psibase::get_result_bytes(n);
        Some(u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?))
    }

    /// Writes a whole block under its name, if it is not there yet.
    pub fn store(digest: &[u8; 32], data: &[u8]) -> bool {
        let final_name = name('b', digest);
        if size(&final_name).is_some() {
            return true;
        }
        let pending = name('p', digest);
        unsafe {
            // What an interrupted attempt left is not continued.
            fileRemove(pending.as_ptr(), pending.len() as u32, 1);
            fileAppend(pending.as_ptr(), pending.len() as u32, data.as_ptr(), data.len() as u32) == 0
                && fileCommit(pending.as_ptr(), pending.len() as u32, final_name.as_ptr(), final_name.len() as u32) == 0
        }
    }

    pub fn remove(digest: &[u8; 32]) {
        let final_name = name('b', digest);
        unsafe {
            fileRemove(final_name.as_ptr(), final_name.len() as u32, 0);
        }
    }
}

fn digest_of(sum: &Checksum256) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(sum.as_ref());
    out
}

fn account_of(name: &str) -> Option<AccountNumber> {
    xfiles_wire::number_of(name).map(AccountNumber::new)
}

#[psibase::service(name = "x-files", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{account_of, files, DEFAULT_QUOTA, MAX_NONCES};
    use psibase::services::x_admin::Wrapper as XAdmin;
    use psibase::*;
    use xfiles_wire as wire;

    const X_HTTP: AccountNumber = account!("x-http");
    const HOSTS: AccountNumber = hosts::Wrapper::SERVICE;
    const KEY_ROOTS: AccountNumber = key_roots::Wrapper::SERVICE;

    // ---- replies -----------------------------------------------------------

    /// ANY PAGE MAY READ AN ANSWER. Nothing here is answered on the
    /// strength of something a browser adds by itself: no cookie is read,
    /// and what says who asks is a token only the account's own client
    /// holds. What keeps a page from contacting a host at all is the
    /// page's own policy and the dock's list, not this.
    fn cors() -> Vec<HttpHeader> {
        vec![
            HttpHeader::new("Access-Control-Allow-Origin", "*"),
            HttpHeader::new("Access-Control-Allow-Methods", "GET, POST, OPTIONS"),
            HttpHeader::new("Access-Control-Allow-Headers", "Authorization, Content-Type"),
            HttpHeader::new("Access-Control-Max-Age", "600"),
            HttpHeader::new("Access-Control-Expose-Headers", "X-Files-State, Retry-After"),
            HttpHeader::new("Cache-Control", "no-store"),
        ]
    }

    /// 503 with its reason as a word a client can act on (`X-Files-State`:
    /// `wire::state::*`), beside the words for a person.
    fn unready(why: (&'static str, &'static str)) -> Option<HttpReply> {
        let mut headers = cors();
        headers.push(HttpHeader::new("X-Files-State", why.0));
        headers.push(HttpHeader::new("Retry-After", "10"));
        Some(HttpReply { status: 503, contentType: "text/plain".into(), body: why.1.as_bytes().to_vec().into(), headers })
    }

    const NOT_SET_UP: (&str, &str) = (wire::state::NOT_SET_UP, "this node's owner has not said which host it is");

    fn text(status: u16, message: &str) -> Option<HttpReply> {
        Some(HttpReply { status, contentType: "text/plain".into(), body: message.as_bytes().to_vec().into(), headers: cors() })
    }

    thread_local! {
        /// The request being answered asked for `application/json`.
        static AS_JSON: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    }

    /// A record: pssz, or (to `Accept: application/json`) the same record
    /// as psio writes it in JSON, for a page that only shows it. What is
    /// SIGNED is checked from the pssz bytes.
    fn packed<T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::json::JsonText>(value: &T) -> Option<HttpReply> {
        if AS_JSON.with(|j| j.get()) {
            return Some(HttpReply { status: 200, contentType: "application/json".into(), body: psio::to_ijson(value).into_bytes().into(), headers: cors() });
        }
        Some(HttpReply { status: 200, contentType: "application/octet-stream".into(), body: psio::to_pssz(value).into(), headers: cors() })
    }

    fn now_ms() -> u64 {
        let mut nanos = 0u64;
        unsafe { native_raw::clockTimeGet(0, &mut nanos) };
        nanos / 1_000_000
    }

    fn random<const N: usize>() -> [u8; N] {
        let mut out = [0u8; N];
        unsafe { native_raw::getRandom(out.as_mut_ptr(), N) };
        out
    }

    fn id_of(bytes: &[u8]) -> Checksum256 {
        wire::sha256(bytes).into()
    }

    // ---- the chain, at the head block --------------------------------------

    struct Head {
        chain_id: [u8; 32],
        block: u32,
        block_ms: u64,
    }

    /// The head block this node has, or why it cannot vouch for the chain.
    fn head(now: u64) -> Result<Head, (&'static str, &'static str)> {
        let db = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status: Option<StatusRow> = kv_get(&db, &status_key()).ok().flatten();
        let Some(status) = status else { return Err((wire::state::NO_CHAIN, "this node has no chain yet")) };
        let Some(head) = status.head else { return Err((wire::state::NO_CHAIN, "this node has no chain yet")) };
        let micros = head.header.time.ticks() as i64;
        let block_ms = (micros / 1000).max(0) as u64;
        if now.saturating_sub(block_ms) > wire::MAX_LAG_MS {
            return Err((wire::state::CATCHING_UP, "this host is catching up with the network. Try again shortly"));
        }
        let mut chain_id = [0u8; 32];
        chain_id.copy_from_slice(status.chainId.as_ref());
        Ok(Head { chain_id, block: head.header.blockNum, block_ms })
    }

    fn config() -> Option<Config> {
        ConfigTable::read().get_index_pk().get(&())
    }

    /// A chain service's table, read at the head block. This service is
    /// node-local and privileged: it opens the chain's rows itself, read
    /// only (the `db` service lets a service read only its own).
    fn on_chain<R: TableRecord, T: Table<R>>(service: AccountNumber) -> T {
        T::from_handle(KvHandle::open_direct(DbId::Service, &psio::to_key(&(service, T::TABLE_INDEX)), KvMode::Read))
    }

    fn my_row(me: AccountNumber) -> Option<hosts::tables::Host> {
        on_chain::<_, hosts::tables::HostTable>(HOSTS).get_index_pk().get(&me)
    }

    fn my_domains(me: AccountNumber) -> Vec<String> {
        on_chain::<_, hosts::tables::DomainTable>(HOSTS).get_index_pk().range((me, String::new())..).take_while(|d| d.host == me).map(|d| d.domain).collect()
    }

    /// The account's signing key in `app`, from the roots the chain has
    /// for it now, and their version.
    fn app_sig_key(account: AccountNumber, app: AccountNumber) -> Result<([u8; 33], u32), &'static str> {
        let Some(roots) = on_chain::<_, key_roots::tables::RootsTable>(KEY_ROOTS).get_index_pk().get(&account) else {
            return Err("this account has published no key roots: it cannot use a host yet");
        };
        if roots.suite != psibase_app_keys::SUITE {
            return Err("this account's key roots are of a kind this host does not know");
        }
        let root = psibase_app_keys::Xpub::decode(&roots.sig_root).map_err(|_| "this account's key roots cannot be read")?;
        let key = psibase_app_keys::app_public(&root, app.value).map_err(|_| "this account has no key in this app")?;
        Ok((key, roots.version))
    }

    /// The domain a request came to: its host without `x-files.` and
    /// without a port.
    fn domain_of(request: &HttpRequest) -> Option<String> {
        let host = request.host.split(':').next()?;
        host.strip_prefix("x-files.").map(str::to_string)
    }

    // ---- who asks ----------------------------------------------------------

    struct Who {
        account: AccountNumber,
        app: AccountNumber,
    }

    fn bearer(request: &HttpRequest, now: u64) -> Option<Who> {
        let token = wire::from_hex(request.get_header("authorization")?.strip_prefix("Bearer ")?)?;
        if token.len() != 32 {
            return None;
        }
        let row = SessionTable::read().get_index_pk().get(&id_of(&token))?;
        (row.exp_ms > now).then_some(Who { account: row.account, app: row.app })
    }

    // ---- what an account uses ----------------------------------------------

    fn period_of(ms: u64) -> u32 {
        // Days since 1970-01-01 to (year, month), proleptic Gregorian.
        let days = (ms / 86_400_000) as i64;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + (month <= 2) as i64;
        (year * 100 + month) as u32
    }

    /// The account's usage row brought to `now`: the time its bytes were
    /// stored is added up, and a new month starts its counters again.
    fn usage(who: &Who, now: u64) -> Usage {
        let mut row = UsageTable::read().get_index_pk().get(&(who.account, who.app)).unwrap_or(Usage { account: who.account, app: who.app, at_ms: now, period: period_of(now), ..Default::default() });
        row.byte_ms += row.bytes as u128 * now.saturating_sub(row.at_ms) as u128;
        row.at_ms = now;
        let period = period_of(now);
        if row.period != period {
            // (What was stored across the boundary is counted in the month
            // it began in: a bill by receipts is exact; this figure is for
            // the person's eyes.)
            row.period = period;
            row.bytes_in = 0;
            row.bytes_out = 0;
            row.requests = 0;
            row.byte_ms = 0;
        }
        row
    }

    fn sweep(now: u64) {
        let nonces = NonceTable::new();
        let old: Vec<Nonce> = nonces.get_index_pk().iter().take(MAX_NONCES).filter(|n| n.exp_ms <= now).collect();
        for n in old {
            nonces.erase(&n.id);
        }
        let sessions = SessionTable::new();
        let old: Vec<Session> = sessions.get_index_pk().iter().take(MAX_NONCES).filter(|s| s.exp_ms <= now).collect();
        for s in old {
            sessions.erase(&s.id);
        }
    }

    // ---- the doors ---------------------------------------------------------

    fn serve_config(request: &HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        // Only the node's administrator (its own socket, or its admin login).
        if let Some(refused) = XAdmin::call().checkAuth(request.clone(), socket) {
            return Some(refused);
        }
        #[derive(serde::Deserialize)]
        struct Set {
            account: String,
            quota: Option<u64>,
        }
        if request.method == "POST" {
            let Ok(set) = serde_json::from_slice::<Set>(&request.body) else { return text(400, "{\"account\": \"<the host's account>\", \"quota\": <bytes for each account, optional>}") };
            let Some(account) = account_of(&set.account) else { return text(400, "not an account") };
            subjective_tx! {
                let table = ConfigTable::new();
                let old = table.get_index_pk().get(&());
                let secret = match old.as_ref() {
                    Some(old) if old.secret.len() == 32 => old.secret.clone(),
                    _ => loop {
                        // (A key of the node's own, made here: it is no person's key.)
                        let candidate = random::<32>();
                        if wire::host_public(&candidate).is_some() {
                            break candidate.to_vec();
                        }
                    },
                };
                let quota = set.quota.or(old.as_ref().map(|o| o.quota)).unwrap_or(DEFAULT_QUOTA);
                table.put(&Config { account, secret, quota }).unwrap();
            }
        } else if request.method != "GET" {
            return text(405, "GET or POST /config");
        }
        let config = config();
        let body = serde_json::json!({
            "account": config.as_ref().map(|c| c.account.to_string()).unwrap_or_default(),
            "key": config.as_ref().and_then(|c| wire::host_public(&c.secret)).map(|k| wire::hex(&k)).unwrap_or_default(),
            "quota": config.as_ref().map(|c| c.quota).unwrap_or(DEFAULT_QUOTA),
        });
        Some(HttpReply { status: 200, contentType: "application/json".into(), body: body.to_string().into_bytes().into(), headers: cors() })
    }

    fn serve_whoami(now: u64) -> Option<HttpReply> {
        let config = config();
        let head = head(now).ok();
        let account = config.as_ref().map(|c| c.account);
        packed(&wire::WhoAmI {
            version: wire::VERSION,
            account: account.map(|a| a.to_string()).unwrap_or_default(),
            domains: match (account, &head) {
                (Some(account), Some(_)) => my_domains(account),
                _ => Vec::new(),
            },
            key: config.as_ref().and_then(|c| wire::host_public(&c.secret)).map(|k| k.to_vec()).unwrap_or_default(),
            block: head.as_ref().map_or(0, |h| h.block),
            block_ms: head.as_ref().map_or(0, |h| h.block_ms),
        })
    }

    fn serve_challenge(request: &HttpRequest, now: u64) -> Option<HttpReply> {
        let Ok(asked) = psio::from_pssz::<wire::Challenge>(&request.body) else { return text(400, "not a challenge") };
        if asked.nonce.len() != 32 {
            return text(400, "a challenge's nonce is 32 bytes");
        }
        let Some(config) = config() else { return unready(NOT_SET_UP) };
        if let Err(why) = head(now) {
            return unready(why);
        }
        // It answers only for the domain the request came to, and only if
        // its account claims that domain on chain.
        if domain_of(request).as_deref() != Some(asked.domain.as_str()) {
            return text(400, "this is not the domain you reached");
        }
        if !my_domains(config.account).contains(&asked.domain) {
            return text(403, "this host has not registered this domain");
        }
        let host_nonce = random::<16>();
        let signed = wire::ChallengeSigned { account: config.account.to_string(), domain: asked.domain, time_ms: now, nonce: asked.nonce, host_nonce: host_nonce.to_vec() };
        let Some(signature) = wire::host_sign(&config.secret, &wire::challenge_digest(&signed)) else { return text(500, "this node could not sign") };
        subjective_tx! {
            sweep(now);
            NonceTable::new().put(&Nonce { id: id_of(&host_nonce), exp_ms: now + wire::NONCE_MS }).unwrap();
        }
        packed(&wire::ChallengeAnswer { signed, signature })
    }

    fn serve_session(request: &HttpRequest, now: u64) -> Option<HttpReply> {
        let Ok(asked) = psio::from_pssz::<wire::SessionRequest>(&request.body) else { return text(400, "not a session statement") };
        let Some(config) = config() else { return unready(NOT_SET_UP) };
        let head = match head(now) {
            Ok(head) => head,
            Err(why) => return unready(why),
        };
        let Some(domain) = domain_of(request) else { return text(400, "not a domain of x-files") };
        let s = &asked.session;
        let (Some(account), Some(app)) = (account_of(&s.account), account_of(&s.app)) else { return text(400, "not an account and an app") };
        let (key, roots_version) = match app_sig_key(account, app) {
            Ok(found) => found,
            Err(why) => return text(403, why),
        };
        if let Err(why) = wire::check_session(&asked, &config.account.to_string(), &domain, &head.chain_id, &key, now) {
            return text(403, why);
        }
        // The nonce: this node issued it, it has not expired, and it is
        // taken HERE, once. A statement seen again finds it gone.
        let nonce_id = id_of(&s.host_nonce);
        let token = random::<32>();
        let expires_ms = s.expires_ms.min(now + wire::MAX_SESSION_MS);
        let mut fresh = false;
        subjective_tx! {
            let nonces = NonceTable::new();
            fresh = nonces.get_index_pk().get(&nonce_id).is_some_and(|n| n.exp_ms > now);
            if fresh {
                nonces.erase(&nonce_id);
                SessionTable::new().put(&Session { id: id_of(&token), account, app, exp_ms: expires_ms }).unwrap();
            }
        }
        if !fresh {
            return text(403, "this statement was used already, or its nonce is not one of this host's: ask for a new challenge");
        }
        packed(&wire::SessionAnswer { token: token.to_vec(), expires_ms, block: head.block, roots_version })
    }

    fn stored_ack(who: &Who) -> Option<wire::RootAck> {
        RootTable::read().get_index_pk().get(&(who.account, who.app)).and_then(|row| psio::from_pssz(&row.ack).ok())
    }

    fn serve_stats(who: &Who, now: u64) -> Option<HttpReply> {
        let config = config()?;
        let row = usage(who, now);
        let ack = stored_ack(who);
        let mine = my_row(config.account).unwrap_or_default();
        packed(&wire::Stats {
            account: who.account.to_string(),
            app: who.app.to_string(),
            bytes: row.bytes,
            blocks: row.blocks,
            files: ack.as_ref().map_or(0, |a| a.root.files),
            root: ack,
            storage_price: mine.storage_price,
            net_price: mine.net_price,
            cpu_price: mine.cpu_price,
            credit_limit: mine.credit_limit,
            period: row.period,
            bytes_in: row.bytes_in,
            bytes_out: row.bytes_out,
            requests: row.requests,
            byte_ms: row.byte_ms,
            block: head(now).map_or(0, |h| h.block),
            quota: config.quota,
        })
    }

    fn serve_block(request: &HttpRequest, who: &Who, id: &str, now: u64) -> Option<HttpReply> {
        let Some(cid) = wire::cid_from_text(id) else { return text(400, "not a content id this host stores") };
        let (codec, digest) = wire::cid_parts(&cid)?;
        let key = (who.account, who.app, Checksum256::from(digest));
        if request.method == "GET" {
            // ONLY THE ACCOUNT THAT STORED IT, in the app it stored it in.
            let Some(pin) = PinTable::read().get_index_pk().get(&key) else { return text(404, "no such block of yours") };
            let name = files::name('b', &digest);
            subjective_tx! {
                let mut row = usage(who, now);
                row.requests += 1;
                row.bytes_out += pin.size as u64;
                UsageTable::new().put(&row).unwrap();
            }
            let mut headers = cors();
            headers.push(HttpHeader::new("X-Psibase-Send-File", &format!("{name};0;{}", pin.size)));
            return Some(HttpReply { status: 200, contentType: "application/octet-stream".into(), body: Vec::new().into(), headers });
        }
        if request.method != "POST" {
            return text(405, "GET or POST /block/<content id>");
        }
        if request.body.len() > wire::MAX_BLOCK {
            return text(413, "a block is at most 1 MiB: a larger file is stored in parts");
        }
        if wire::sha256(&request.body) != digest {
            return text(400, "the bytes do not match the content id");
        }
        let size = request.body.len() as u32;
        let quota = config().map_or(DEFAULT_QUOTA, |c| c.quota);
        let mut answer = (201, "stored");
        // The file first: a block whose row says it is here is here.
        if !files::store(&digest, &request.body) {
            return text(500, "could not store the block");
        }
        subjective_tx! {
            let pins = PinTable::new();
            let mut row = usage(who, now);
            row.requests += 1;
            row.bytes_in += size as u64;
            if pins.get_index_pk().get(&key).is_some() {
                answer = (200, "stored already");
            } else if row.bytes + size as u64 > quota {
                answer = (507, "this would be more than this host keeps for one account");
            } else {
                answer = (201, "stored");
                pins.put(&Pin { account: who.account, app: who.app, digest: digest.into(), codec, size }).unwrap();
                let blocks = BlockTable::new();
                let mut block = blocks.get_index_pk().get(&Checksum256::from(digest)).unwrap_or(Stored { digest: digest.into(), pins: 0, size });
                block.pins += 1;
                blocks.put(&block).unwrap();
                row.bytes += size as u64;
                row.blocks += 1;
            }
            UsageTable::new().put(&row).unwrap();
        }
        if answer.0 == 507 && BlockTable::read().get_index_pk().get(&Checksum256::from(digest)).is_none() {
            files::remove(&digest);
        }
        text(answer.0, answer.1)
    }

    fn serve_delete(who: &Who, id: &str, now: u64) -> Option<HttpReply> {
        let Some(cid) = wire::cid_from_text(id) else { return text(400, "not a content id this host stores") };
        let (_, digest) = wire::cid_parts(&cid)?;
        let key = (who.account, who.app, Checksum256::from(digest));
        let mut found = false;
        let mut last = false;
        subjective_tx! {
            let pins = PinTable::new();
            let mut row = usage(who, now);
            row.requests += 1;
            found = false;
            last = false;
            if let Some(pin) = pins.get_index_pk().get(&key) {
                found = true;
                pins.erase(&key);
                row.bytes = row.bytes.saturating_sub(pin.size as u64);
                row.blocks = row.blocks.saturating_sub(1);
                let blocks = BlockTable::new();
                if let Some(mut block) = blocks.get_index_pk().get(&Checksum256::from(digest)) {
                    block.pins = block.pins.saturating_sub(1);
                    if block.pins == 0 {
                        blocks.erase(&block.digest);
                        last = true;
                    } else {
                        blocks.put(&block).unwrap();
                    }
                }
            }
            UsageTable::new().put(&row).unwrap();
        }
        // The row first, then the file: a file with no row is only lost space.
        if last {
            files::remove(&digest);
        }
        if found {
            text(200, "deleted")
        } else {
            text(404, "no such block of yours")
        }
    }

    fn serve_blocks(request: &HttpRequest, who: &Who) -> Option<HttpReply> {
        let after = match request.query().get("after") {
            None => None,
            Some(id) => match wire::cid_from_text(id).and_then(|cid| wire::cid_parts(&cid)) {
                Some((_, digest)) => Some(digest),
                None => return text(400, "not a content id"),
            },
        };
        use std::ops::Bound::{Excluded, Included};
        let lower = match after {
            None => Included((who.account, who.app, Checksum256::from([0u8; 32]))),
            Some(digest) => Excluded((who.account, who.app, Checksum256::from(digest))),
        };
        let upper = Included((who.account, who.app, Checksum256::from([0xffu8; 32])));
        let mut list = wire::BlockList::default();
        for pin in PinTable::read().get_index_pk().range((lower, upper)) {
            if list.blocks.len() == wire::LIST_PAGE {
                list.more = true;
                break;
            }
            list.blocks.push(wire::BlockRef { cid: wire::cid_bytes(pin.codec, &crate::digest_of(&pin.digest)), size: pin.size });
        }
        packed(&list)
    }

    fn serve_root(request: &HttpRequest, who: &Who, now: u64) -> Option<HttpReply> {
        if request.method == "GET" {
            return match RootTable::read().get_index_pk().get(&(who.account, who.app)) {
                Some(row) => Some(HttpReply { status: 200, contentType: "application/octet-stream".into(), body: row.ack.into(), headers: cors() }),
                None => text(404, "no root yet"),
            };
        }
        if request.method != "POST" {
            return text(405, "GET or POST /root");
        }
        let Ok(update) = psio::from_pssz::<wire::RootUpdate>(&request.body) else { return text(400, "not a root update") };
        let Some(config) = config() else { return unready(NOT_SET_UP) };
        let head = match head(now) {
            Ok(head) => head,
            Err(why) => return unready(why),
        };
        let Some(domain) = domain_of(request) else { return text(400, "not a domain of x-files") };
        let (key, _) = match app_sig_key(who.account, who.app) {
            Ok(found) => found,
            Err(why) => return text(403, why),
        };
        // The root's block is one the account keeps here.
        if let Some((_, digest)) = wire::cid_parts(&update.root.root) {
            if PinTable::read().get_index_pk().get(&(who.account, who.app, Checksum256::from(digest))).is_none() {
                return text(409, "store the root's block first");
            }
        }
        let mut answer: Result<wire::RootAck, &'static str> = Err("not taken");
        subjective_tx! {
            let table = RootTable::new();
            let last = table.get_index_pk().get(&(who.account, who.app)).and_then(|row| psio::from_pssz::<wire::RootAck>(&row.ack).ok());
            answer = wire::check_root(&update, last.as_ref().map(|a| &a.root), &config.account.to_string(), &domain, &who.account.to_string(), &who.app.to_string(), &head.chain_id, &key).and_then(|_| {
                let row = usage(who, now);
                let host_signature = wire::host_sign(&config.secret, &wire::ack_digest(&update.root, &update.signature, now, row.bytes)).ok_or("this node could not sign")?;
                Ok(wire::RootAck { root: update.root.clone(), signature: update.signature.clone(), host_time_ms: now, host_bytes: row.bytes, host_signature })
            });
            if let Ok(ack) = &answer {
                table.put(&RootRow { account: who.account, app: who.app, sequence: ack.root.sequence, ack: psio::to_pssz(ack) }).unwrap();
            }
        }
        match answer {
            Ok(ack) => packed(&ack),
            Err(why) => text(409, why),
        }
    }

    #[action]
    fn serveSys(request: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        if get_sender() != X_HTTP {
            abort_message("Wrong sender");
        }
        if request.method == "OPTIONS" {
            return Some(HttpReply { status: 200, contentType: String::new(), body: Vec::new().into(), headers: cors() });
        }
        AS_JSON.with(|j| j.set(request.get_header("accept").is_some_and(|accept| accept.contains("application/json"))));
        let path = request.path().to_string();
        let now = now_ms();
        match path.as_str() {
            "/config" => return serve_config(&request, socket),
            // Tiny, never kept by anything between, nothing recorded.
            "/ping" => return if request.method == "GET" { text(200, "") } else { text(405, "GET /ping") },
            "/whoami" => return if request.method == "GET" { serve_whoami(now) } else { text(405, "GET /whoami") },
            "/challenge" => return if request.method == "POST" { serve_challenge(&request, now) } else { text(405, "POST /challenge") },
            "/session" => return if request.method == "POST" { serve_session(&request, now) } else { text(405, "POST /session") },
            _ => {}
        }
        let known = path == "/stats" || path == "/blocks" || path == "/root" || path.starts_with("/block/") || path.starts_with("/delete/");
        if !known {
            return None;
        }
        let Some(who) = bearer(&request, now) else { return text(401, "open a session first: POST /challenge, then POST /session") };
        match path.as_str() {
            "/stats" if request.method == "GET" => serve_stats(&who, now),
            "/blocks" if request.method == "GET" => serve_blocks(&request, &who),
            "/root" => serve_root(&request, &who, now),
            _ if path.starts_with("/block/") => serve_block(&request, &who, &path["/block/".len()..], now),
            _ if path.starts_with("/delete/") && request.method == "POST" => serve_delete(&who, &path["/delete/".len()..], now),
            _ => text(405, "not a way to ask this"),
        }
    }
}
