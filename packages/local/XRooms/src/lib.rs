//! Public rooms over authenticated, node-local XIntro streams.
mod graph;
mod mesh;
mod wire;
#[psibase::service(name = "x-rooms")]
pub mod service {
    use super::{graph, mesh, wire::*};
    use psibase::*;
    use psio::{from_pssz, to_pssz, PsszPack, PsszUnpack};
    use std::collections::BTreeMap;

    const LIVE: &[u8] = &[10];
    const LAYOUT: &[u8] = &[11];
    #[derive(Clone, PsszPack, PsszUnpack)]
    pub(super) struct Lease {
        pub(super) app: AccountNumber,
        pub(super) room: String,
        owner: AccountNumber,
        handle: u64,
        pub(super) member: Member,
    }
    fn session() -> KvHandle {
        KvHandle::new(
            DbId::Session,
            &psio::to_key(&get_service()),
            KvMode::ReadWrite,
        )
    }
    fn status() -> StatusRow {
        kv_get::<StatusRow, _>(
            &KvHandle::new(DbId::Native, &[], KvMode::Read),
            &status_key(),
        )
        .unwrap()
        .unwrap()
    }
    pub(super) fn live(db: &KvHandle) -> Vec<Lease> {
        kv_get_bytes(db, LIVE)
            .map(|v| from_pssz(&v).unwrap())
            .unwrap_or_default()
    }
    pub(super) fn wake(ms: u32) {
        native::call(
            get_service(),
            account!("x-peers"),
            MethodNumber::from("wake"),
            &to_pssz(&(ms,)),
            0,
        )
        .expect("schedule RoomLink");
    }
    fn publish(handles: Vec<u64>, event: PeerUpdate) {
        if !handles.is_empty() {
            native::call(
                get_service(),
                account!("x-intro"),
                MethodNumber::from("publish"),
                &to_pssz(&(handles, to_pssz(&event))),
                0,
            )
            .expect("publish");
        }
    }
    pub(super) fn signal(l: &Lease, from: u64, s: &Signal) {
        let mut packet = s.clone();
        packet.peer = from;
        publish(
            vec![l.handle],
            PeerUpdate {
                id: 0,
                peers: vec![],
                removed: vec![],
                signals: vec![packet],
            },
        );
    }
    fn view_key(id: u64) -> Vec<u8> {
        psio::to_key(&(12u8, id))
    }
    fn view(db: &KvHandle, id: u64) -> Option<Vec<u64>> {
        kv_get_bytes(db, &view_key(id)).and_then(|v| from_pssz(&v).ok())
    }
    pub(super) fn assigned(db: &KvHandle, id: u64, peer: u64) -> bool {
        view(db, id).is_some_and(|v| v.contains(&peer))
    }
    pub(super) fn member_id(key: &[u8]) -> u64 {
        u64::from_le_bytes(sha256(key)[..8].try_into().unwrap())
    }
    // Only local sockets have full membership records. Each view holds at
    // most eight ids. On an unchanged renewal, do no per-subscriber work.
    pub(super) fn update(db: &KvHandle, leases: &[Lease], paths: &[mesh::Route], site: u64) {
        let digest = *sha256(&to_pssz(&(leases.to_vec(), site, mesh::summary(paths))));
        if kv_get_bytes(db, LAYOUT).is_some_and(|v| v == digest) {
            return;
        }
        kv_put_bytes(db, LAYOUT, &digest);
        let mut rooms = BTreeMap::new();
        for l in leases {
            rooms
                .entry((l.app.value, &l.room))
                .or_insert_with(Vec::new)
                .push(l);
        }
        for ((_, room), group) in rooms {
            let local = graph::local(group.len());
            let mut edges = local
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|&i| group[i].member.clone())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            mesh::bridge(paths, site, group[0].app, room, &mut edges);
            for (l, mut peers) in group.iter().zip(edges) {
                let id = l.member.id;
                peers.retain(|m| m.id != id);
                peers.sort_by_key(|m| m.id);
                peers.dedup_by_key(|m| m.id);
                let ids: Vec<_> = peers.iter().map(|m| m.id).collect();
                let old = view(db, id);
                if old.as_ref() == Some(&ids) {
                    continue;
                }
                let first = old.is_none();
                let previous = old.unwrap_or_default();
                peers.retain(|m| !previous.contains(&m.id));
                let removed = previous.into_iter().filter(|n| !ids.contains(n)).collect();
                kv_put_bytes(db, &view_key(id), &to_pssz(&ids));
                publish(
                    vec![l.handle],
                    PeerUpdate {
                        id: if first { id } else { 0 },
                        peers,
                        removed,
                        signals: vec![],
                    },
                );
            }
        }
    }
    fn event(
        db: &KvHandle,
        now: u32,
        handle: u64,
        user: AccountNumber,
        app: AccountNumber,
        kind: u8,
        data: &[u8],
    ) -> bool {
        let mut leases = live(db);
        let held = leases
            .iter()
            .position(|l| l.handle == handle && l.owner == user && l.app == app);
        match kind {
            240 if held.is_none() => {
                let Ok(j) = from_pssz::<Join>(data) else {
                    return false;
                };
                if !mesh::valid_room(&j.room)
                    || j.key.len() != 33
                    || !matches!(j.key[0], 2 | 3)
                    || leases.len() >= 2048
                    || leases
                        .iter()
                        .filter(|l| l.app == app && l.owner == user)
                        .count()
                        >= 6
                {
                    return false;
                }
                let id = member_id(&j.key);
                if id == 0 || leases.iter().any(|l| l.member.id == id) {
                    return false;
                }
                let member = Member { id, key: j.key };
                leases.push(Lease {
                    app,
                    owner: user,
                    handle,
                    room: j.room,
                    member,
                });
                kv_put_bytes(db, LIVE, &to_pssz(&leases));
                wake(60);
            }
            241 => {
                let Some(idx) = held else { return false };
                let Ok(s) = from_pssz::<Signal>(data) else {
                    return false;
                };
                let me = &leases[idx];
                if s.peer == me.member.id
                    || !s.description.starts_with("v=0\r\n")
                    || s.description.len() > 3800
                {
                    return false;
                }
                // An edge can be retired during gathering. Ignore late SDP
                // without closing the active subscription.
                if !assigned(db, me.member.id, s.peer) {
                    return true;
                }
                if let Some(target) = leases
                    .iter()
                    .find(|l| l.app == app && l.room == me.room && l.member.id == s.peer)
                {
                    signal(target, me.member.id, &s);
                } else {
                    mesh::send(
                        db,
                        &mesh::routes(db, now),
                        app,
                        &me.room,
                        me.member.id,
                        &s,
                        now,
                    );
                    wake(10);
                }
            }
            242 => {
                if let Some(idx) = held {
                    let old = &leases[idx];
                    kv_remove_bytes(db, &view_key(old.member.id));
                    let last = leases
                        .iter()
                        .rposition(|l| l.app == old.app && l.room == old.room)
                        .unwrap();
                    leases.swap(idx, last);
                    leases.remove(last);
                    kv_put_bytes(db, LIVE, &to_pssz(&leases));
                    wake(60);
                }
            }
            _ => return false,
        }
        true
    }
    #[action]
    fn uiStream(
        handle: u64,
        user: AccountNumber,
        app: AccountNumber,
        kind: u8,
        data: Vec<u8>,
    ) -> bool {
        if get_sender() != account!("x-intro")
            || data.len() > 4096
            || user.value == 0
            || app.value == 0
        {
            return false;
        }
        let now = status().current.time.ticks();
        let db = session();
        subjective_tx! {event(&db,now,handle,user,app,kind,&data)}
    }
    #[action]
    fn peerTick(data: Vec<u8>) -> Vec<u8> {
        if get_sender() != account!("x-peers") || data.len() > 56000 {
            return vec![];
        }
        let state = status();
        let db = session();
        subjective_tx! {mesh::tick(&db,state.current.time.ticks(),*state.chainId,&data)}
    }
}
