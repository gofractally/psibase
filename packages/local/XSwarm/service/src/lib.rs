//! `x-swarm`: THE NETWORK'S TRACKER, a node-local service on the network's
//! own nodes (packages/user/PsiTube/DESIGN.md, 4.1; rule R2).
//!
//! Viewers of one video who turned sharing on find each other here: a
//! viewer's page opens ONE socket, says "I am in this video" with some
//! WebRTC offers, and this service hands each offer to another viewer of
//! the same video and carries the answer back. After that the two talk to
//! each other and this service is out of it. IT CARRIES NO MEDIA.
//!
//! WHO IS LET IN: nobody without a PASS, which the video's HOST signs for
//! an account that may read the video there (`xfiles_wire::SwarmPass`).
//! The pass is checked here against the key the Hosts registry has for
//! that host, is good for seconds, and admits ONE socket. There is no
//! anonymous socket.
//!
//! WHAT A SOCKET CAN REACH: the peers of the video its pass names, and
//! nothing else. Every message is filed under THE PASS'S manifest id
//! whatever room it names, and a socket is one peer id for its life.
//!
//! WHAT THIS SERVICE HOLDS: no key and no secret (it only verifies). Its
//! rows are the node's memory of live sockets (gone with the node's
//! session) and the ids of passes already used, kept until they end.
//! NO TIMER: old rows are cleared when a request comes.
//!
//! THE SILENT AND THE FULL ROOM: a socket that said nothing for two
//! announce intervals is closed and leaves its rooms, when somebody else
//! speaks or arrives (a few a request). A room keeps at most `max_peers`
//! peers (2,000 unless the node's operator set another: `/config`, on the
//! node's own socket only):
//! a new one is not taken into a full room (it plays from the host), one
//! that is in keeps its place.
//!
//! NOT BUILT: counting a socket's work to the account's usage (the pass
//! names who is charged; DESIGN.md 4.1.1, awaiting a ruling).
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// A live socket: who it is, the one video it is in, the one peer it is.
    #[table(name = "SocketTable", index = 0, db = "Session")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Viewer {
        pub socket: i32,
        pub account: AccountNumber,
        /// The digest of the manifest block the pass named.
        pub video: Checksum256,
        /// The peer id of its first message; "": it has said nothing yet.
        pub peer: String,
        /// The rooms (the library's info hashes) of that video it announced in.
        pub rooms: Vec<String>,
        pub opened_ms: u64,
        /// Its allowance (thousandths of a message) as of `units_ms`.
        pub units: u32,
        pub units_ms: u64,
        /// How many announces it made: turns the choice of who is handed its offers.
        pub turn: u64,
    }
    impl Viewer {
        #[primary_key]
        pub fn pk(&self) -> i32 {
            self.socket
        }
        #[secondary_key(1)]
        pub fn by_account(&self) -> (AccountNumber, i32) {
            (self.account, self.socket)
        }
        /// When it last said anything (`units_ms`: its opening, until it speaks): the silent are found oldest first.
        #[secondary_key(2)]
        pub fn by_heard(&self) -> (u64, i32) {
            (self.units_ms, self.socket)
        }
    }

    /// A peer in a room of a video.
    #[table(name = "PeerTable", index = 1, db = "Session")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct PeerRow {
        /// sha256 of the video's digest and the room's name: a room of ONE video.
        pub room: Checksum256,
        /// sha256 of the peer id.
        pub peer: Checksum256,
        pub socket: i32,
    }
    impl PeerRow {
        #[primary_key]
        pub fn pk(&self) -> (Checksum256, Checksum256) {
            (self.room.clone(), self.peer.clone())
        }
    }

    /// How many peers a room holds (the rows of `PeerTable` under it): kept, so that nothing is counted to know it.
    #[table(name = "RoomTable", index = 3, db = "Session")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Room {
        pub room: Checksum256,
        pub peers: u32,
    }
    impl Room {
        #[primary_key]
        pub fn pk(&self) -> Checksum256 {
            self.room.clone()
        }
    }

    /// What the node's operator set (`POST /config` on the node's own socket). No row: nothing was set.
    #[table(name = "ConfigTable", index = 4, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Config {
        /// The most peers one room keeps. 0: the default (`core::MAX_PEERS`, 2,000).
        pub max_peers: u32,
    }
    impl Config {
        #[primary_key]
        pub fn pk(&self) {}
    }

    /// A pass that was used: its id is not taken again while it could still admit (its end by the host's
    /// clock and the tolerance between the two clocks: `wire::swarm_pass_forget_ms`).
    #[table(name = "UsedTable", index = 2, db = "Subjective")]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Used {
        pub id: Checksum256,
        pub expires_ms: u64,
    }
    impl Used {
        #[primary_key]
        pub fn pk(&self) -> Checksum256 {
            self.id.clone()
        }
        #[secondary_key(1)]
        pub fn by_end(&self) -> (u64, Checksum256) {
            (self.expires_ms, self.id.clone())
        }
    }
}

#[psibase::service(name = "x-swarm", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::services::x_admin::Wrapper as XAdmin;
    use psibase::services::x_http::Wrapper as XHttp;
    use psibase::*;
    use x_swarm_core as core;
    use xfiles_wire as wire;

    const HOSTS: AccountNumber = hosts::Wrapper::SERVICE;
    /// A text frame of a websocket.
    const TEXT: u32 = 1;
    /// How many ended passes one request forgets.
    const FORGET: usize = 64;
    /// The most rooms of its video one socket announces in (the library: one a stream).
    const MAX_ROOMS: usize = 4;

    fn now_ms() -> u64 {
        let mut nanos = 0u64;
        unsafe { native_raw::clockTimeGet(0, &mut nanos) };
        nanos / 1_000_000
    }

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    fn text(status: u16, message: &str) -> Option<HttpReply> {
        Some(HttpReply {
            status,
            contentType: "text/plain".into(),
            body: message.as_bytes().to_vec().into(),
            headers: Vec::new(),
        })
    }

    /// THE KEY THE HOSTS REGISTRY HAS FOR `host`, read at the head block
    /// (this service is node-local and privileged: it opens the chain's
    /// row itself, read only). None: no such host, or it published no key.
    fn host_key(host: &str) -> Option<Vec<u8>> {
        let account = AccountNumber::from_exact(host).ok()?;
        let table: hosts::tables::HostTable = Table::from_handle(KvHandle::open_direct(
            DbId::Service,
            &psio::to_key(&(HOSTS, <hosts::tables::HostTable as Table<hosts::tables::Host>>::TABLE_INDEX)),
            KvMode::Read,
        ));
        table.get_index_pk().get(&account).map(|row| row.host_key).filter(|key| !key.is_empty())
    }

    /// THE NETWORK THIS NODE IS ON: its chain id. None: the node has no chain yet (nobody is admitted).
    fn chain_id() -> Option<[u8; 32]> {
        let db = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status: StatusRow = kv_get(&db, &status_key()).ok().flatten()?;
        AsRef::<[u8]>::as_ref(&status.chainId).try_into().ok()
    }

    fn room_of(video: &Checksum256, info_hash: &str) -> Checksum256 {
        let mut named = AsRef::<[u8]>::as_ref(video).to_vec();
        named.extend_from_slice(info_hash.as_bytes());
        wire::sha256(&named).into()
    }

    fn peer_of(peer_id: &str) -> Checksum256 {
        wire::sha256(peer_id.as_bytes()).into()
    }

    /// Sends a text frame; a socket that is gone is not an error of the sender's.
    fn say(socket: i32, message: &str) {
        let _ = socket_send(socket, message.as_bytes(), TEXT);
    }

    const ZERO: [u8; 32] = [0; 32];
    const FULL: [u8; 32] = [0xff; 32];

    /// How many peers `room` holds.
    fn room_count(room: &Checksum256) -> u32 {
        RoomTable::new().get_index_pk().get(room).map_or(0, |row| row.peers)
    }

    /// One peer fewer in `room`; an empty room has no row.
    fn room_less(room: &Checksum256) {
        let rooms = RoomTable::new();
        match room_count(room) {
            0 | 1 => rooms.erase(room),
            peers => rooms.put(&Room { room: room.clone(), peers: peers - 1 }).unwrap(),
        }
    }

    /// `row`'s socket leaves every room it is in, and is no socket of this service any more. INSIDE A TRANSACTION.
    fn leave(row: &Viewer) {
        let peers = PeerTable::new();
        for name in &row.rooms {
            let room = room_of(&row.video, name);
            let key = (room.clone(), peer_of(&row.peer));
            // (Only its own place: a peer id another socket of the room holds now is that socket's.)
            if peers.get_index_pk().get(&key).is_some_and(|peer| peer.socket == row.socket) {
                peers.erase(&key);
                room_less(&room);
            }
        }
        SocketTable::new().erase(&row.socket);
    }

    /// THE SILENT GO WHEN SOMEBODY ELSE SPEAKS OR ARRIVES (there is no timer): the sockets heard longest ago, a
    /// few a request, leave their rooms here; the caller closes them after its transaction. Never `but`.
    /// INSIDE A TRANSACTION.
    fn sweep(now: u64, but: i32) -> Vec<i32> {
        let Some(edge) = core::silent_before(now) else {
            return Vec::new();
        };
        let silent: Vec<Viewer> = SocketTable::new().get_index_by_heard().range((0, i32::MIN)..(edge, i32::MIN)).filter(|row| row.socket != but).take(core::SWEEP).collect();
        for row in &silent {
            leave(row);
        }
        silent.into_iter().map(|row| row.socket).collect()
    }

    // ---- the operator's door ------------------------------------------------
    //
    // `/config` IS ANSWERED ON THE NODE'S OWN (UNIX) SOCKET AND ON NO OTHER, as x-files' operator doors are:
    // whoever can open that socket file is the operator. Nothing that arrives over TCP is heard here, and no page
    // (a request that names an `Origin` is refused; what is posted must say it is JSON). A PEER SETS NOTHING.

    fn on_node_socket(socket: Option<i32>) -> bool {
        let Some(fd) = socket else { return false };
        let db = KvHandle::new(DbId::NativeSession, &[], KvMode::Read);
        let row: Option<SocketRow> = kv_get(&db, &socket_key(fd)).ok().flatten();
        matches!(row.map(|row| row.info), Some(SocketInfo::HttpSocketInfo(HttpSocketInfo { endpoint: Some(SocketEndpoint::LocalEndpoint(_)), .. })))
    }

    /// The bound of a room now: the operator's, or the default. INSIDE A TRANSACTION.
    fn room_bound() -> u32 {
        core::room_bound(ConfigTable::new().get_index_pk().get(&()).map_or(0, |row| row.max_peers))
    }

    fn serve_config(request: &HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        if !on_node_socket(socket) {
            return text(403, "this door is answered on the node's own socket only");
        }
        if request.get_header("origin").is_some() {
            return text(403, "this door answers no page");
        }
        if let Some(refused) = XAdmin::call().checkAuth(request.clone(), socket) {
            return Some(refused);
        }
        if request.method == "POST" {
            #[derive(serde::Deserialize)]
            struct Set {
                max_peers: u64,
            }
            if !request.contentType.to_ascii_lowercase().starts_with("application/json") {
                return text(415, "post application/json");
            }
            let Some(set) = serde_json::from_slice::<Set>(&request.body).ok().filter(|set| core::bound_ok(set.max_peers)) else {
                return text(400, "{\"max_peers\": <the most peers a room keeps, 1 to 100000; 0: the default, 2000>}");
            };
            subjective_tx! {
                ConfigTable::new().put(&Config { max_peers: set.max_peers as u32 }).unwrap();
            }
        } else if request.method != "GET" {
            return text(405, "GET or POST");
        }
        let mut set = 0;
        subjective_tx! {
            set = ConfigTable::new().get_index_pk().get(&()).map_or(0, |row| row.max_peers);
        }
        Some(HttpReply {
            status: 200,
            contentType: "application/json".into(),
            body: serde_json::json!({ "max_peers": core::room_bound(set), "set": set != 0, "default": core::MAX_PEERS }).to_string().into_bytes().into(),
            headers: Vec::new(),
        })
    }

    #[action]
    fn serveSys(request: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        if request.path() == "/config" {
            return serve_config(&request, socket);
        }
        if request.path() != "/v1/socket" {
            return None;
        }
        let (Some(socket), Some(key)) = (socket, core::handshake_key(|name| request.get_header(name))) else {
            let mut reply = text(426, "/v1/socket is a websocket")?;
            reply.headers.push(HttpHeader::new("Upgrade", "websocket"));
            return Some(reply);
        };
        // WHO THE SOCKET IS, AND WHICH VIDEO: the pass says both, and nothing else here does. One answer
        // for every pass that does not admit, whatever is wrong with it.
        const NO: &str = "a pass of the video's host is required";
        let now = now_ms();
        let query = request.query();
        let Some(chain) = chain_id() else {
            return text(403, NO);
        };
        let Ok(pass) = wire::swarm_pass_open(query.get("pass").map_or("", String::as_str), now, &chain, host_key) else {
            return text(403, NO);
        };
        let (Ok(account), Some((_, video))) = (AccountNumber::from_exact(&pass.account), wire::cid_parts(&pass.manifest)) else {
            return text(403, NO);
        };
        let id: Checksum256 = wire::sha256(&pass.id).into();
        // 0: admitted; 1: the pass was used; 2: the account holds its sockets already.
        let mut verdict = 0u8;
        let mut gone: Vec<i32> = Vec::new();
        subjective_tx! {
            gone = sweep(now, socket);
            let used = UsedTable::new();
            let ended: Vec<Used> = used.get_index_by_end().range((0, ZERO.into())..(now, ZERO.into())).take(FORGET).collect();
            for old in ended {
                used.erase(&old.id);
            }
            verdict = if used.get_index_pk().get(&id).is_some() {
                1
            } else if SocketTable::new().get_index_by_account().range((account, i32::MIN)..=(account, i32::MAX)).count() >= core::MAX_SOCKETS {
                2
            } else {
                // ONE PASS, ONE SOCKET: taken now, before anything is opened.
                used.put(&Used { id: id.clone(), expires_ms: wire::swarm_pass_forget_ms(&pass) }).unwrap();
                0
            };
        }
        for silent in gone {
            XHttp::call().asyncClose(silent);
        }
        match verdict {
            0 => {}
            1 => return text(403, NO),
            _ => return text(429, "this account has its sockets here already"),
        }
        XHttp::call().accept(
            socket,
            HttpReply {
                status: 101,
                contentType: String::new(),
                body: Vec::new().into(),
                headers: vec![
                    HttpHeader::new("Upgrade", "websocket"),
                    HttpHeader::new("Connection", "Upgrade"),
                    HttpHeader::new("Sec-WebSocket-Accept", &core::accept_key(key)),
                ],
            },
        );
        subjective_tx! {
            SocketTable::new()
                .put(&Viewer {
                    socket,
                    account,
                    video: video.into(),
                    peer: String::new(),
                    rooms: Vec::new(),
                    opened_ms: now,
                    units: core::BURST * 1000,
                    units_ms: now,
                    turn: 0,
                })
                .unwrap();
        }
        XHttp::call().setCallback(socket, MethodNumber::from("recv"), MethodNumber::from("close"));
        None
    }

    /// A message from a viewer's socket (called by the node's http service).
    #[action]
    fn recv(socket: i32, data: Vec<u8>, flags: u32) {
        check(get_sender() == XHttp::SERVICE, "Wrong sender");
        let now = now_ms();
        let said = (flags == TEXT).then(|| std::str::from_utf8(&data).ok()).flatten().and_then(core::read);
        // What is to be sent, decided inside the transaction and sent after it.
        let mut out: Vec<(i32, String)> = Vec::new();
        let mut known = false;
        let mut end = false;
        let mut gone: Vec<i32> = Vec::new();
        subjective_tx! {
            out.clear();
            known = false;
            end = false;
            gone = sweep(now, socket);
            let sockets = SocketTable::new();
            if let Some(mut row) = sockets.get_index_pk().get(&socket) {
                known = true;
                // Its hour is over, or it sent what is no text frame: closed. A viewer who goes on needs a new pass.
                if now.saturating_sub(row.opened_ms) > core::SOCKET_LIFE_MS || flags != TEXT {
                    end = true;
                } else {
                    // One unit a message, whatever it says.
                    let units = core::units_at(row.units, row.units_ms, now);
                    let allowed = units >= 1000;
                    row.units = if allowed { units - 1000 } else { units };
                    row.units_ms = now;
                    if let (true, Some(said)) = (allowed, &said) {
                        // A SOCKET IS ONE PEER: the id of its first message, and no other after it.
                        if row.peer.is_empty() {
                            row.peer = said.peer_id().to_string();
                        }
                        if row.peer == said.peer_id() {
                            // FILED UNDER THE PASS'S VIDEO, whatever room the message names.
                            let room = room_of(&row.video, said.info_hash());
                            let me = peer_of(&row.peer);
                            let peers = PeerTable::new();
                            match said {
                                core::Said::Announce { info_hash, peer_id, offers } => {
                                    let joined = row.rooms.iter().any(|name| name == info_hash);
                                    if joined || row.rooms.len() < MAX_ROOMS {
                                        if !joined {
                                            row.rooms.push(info_hash.clone());
                                        }
                                        // A NEW PEER IS TAKEN ONLY INTO A ROOM THAT HAS ROOM (the silent went first, above); one
                                        // that is in it already keeps its place.
                                        let held = peers.get_index_pk().get(&(room.clone(), me.clone())).is_some();
                                        // THE ROOM'S PEERS, as far as an announce looks (this is the one walk of them).
                                        let seen: Vec<PeerRow> = peers
                                            .get_index_pk()
                                            .range((room.clone(), ZERO.into())..=(room.clone(), FULL.into()))
                                            .take(core::MAX_LOOKED + 1)
                                            .collect();
                                        let mut count = room_count(&room);
                                        // A KEPT COUNT THAT IS WRONG IS PUT RIGHT HERE, where it can be known for certain: the walk
                                        // reached the room's end, so what it saw is the room. (Past what is looked at nothing is known.)
                                        if let Some(whole) = core::whole_room(seen.len()) {
                                            if whole != count {
                                                count = whole;
                                                match count {
                                                    0 => RoomTable::new().erase(&room),
                                                    _ => RoomTable::new().put(&Room { room: room.clone(), peers: count }).unwrap(),
                                                }
                                            }
                                        }
                                        if held || core::room_takes(count, room_bound()) {
                                        if !held {
                                            RoomTable::new().put(&Room { room: room.clone(), peers: count + 1 }).unwrap();
                                        }
                                        peers.put(&PeerRow { room: room.clone(), peer: me.clone(), socket }).unwrap();
                                        let others: Vec<PeerRow> = seen.into_iter().filter(|peer| peer.peer != me).take(core::MAX_LOOKED).collect();
                                        row.turn += 1;
                                        // (The count is the room's own, kept as peers come and go; not how many were looked at.)
                                        out.push((socket, core::announced(info_hash, room_count(&room) as usize)));
                                        for (offer, to) in offers.iter().zip(core::handed(offers.len(), others.len(), row.turn)) {
                                            out.push((others[to].socket, core::offer_for(info_hash, peer_id, offer)));
                                        }
                                        }
                                    }
                                }
                                core::Said::Answer { info_hash, peer_id, to_peer_id, offer_id, sdp } => {
                                    // To the ONE peer of this video's room that has that id, and to nobody else.
                                    if let Some(to) = peers.get_index_pk().get(&(room, peer_of(to_peer_id))) {
                                        out.push((to.socket, core::answer_for(info_hash, peer_id, offer_id, sdp)));
                                    }
                                }
                                core::Said::Stopped { info_hash, .. } => {
                                    if peers.get_index_pk().get(&(room.clone(), me.clone())).is_some_and(|peer| peer.socket == socket) {
                                        peers.erase(&(room.clone(), me));
                                        room_less(&room);
                                    }
                                    row.rooms.retain(|name| name != info_hash);
                                }
                            }
                        }
                    }
                    sockets.put(&row).unwrap();
                }
            }
        }
        for silent in gone {
            XHttp::call().asyncClose(silent);
        }
        check(known, "Not a socket of this service");
        if end {
            XHttp::call().asyncClose(socket);
            return;
        }
        for (to, message) in out {
            say(to, &message);
        }
    }

    /// A socket closed (called by the node's http service): it leaves its rooms.
    #[action]
    fn close(socket: i32) {
        check(get_sender() == XHttp::SERVICE, "Wrong sender");
        subjective_tx! {
            if let Some(row) = SocketTable::new().get_index_pk().get(&socket) {
                leave(&row);
            }
        }
    }
}
