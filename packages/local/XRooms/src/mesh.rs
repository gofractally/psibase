//! Gossip only a site's bounded bridge sample. No remote roster pages.
//! Signals follow the selected path to the target bridge endpoint.
use super::{
    graph,
    service::{assigned, live, member_id, signal, update, wake},
    wire::{Member, Signal},
};
use psibase::*;
use psio::{from_pssz, to_pssz, PsszPack, PsszUnpack};
use std::collections::{BTreeMap, BTreeSet};
type Hash = [u8; 32];
const MAX_HOPS: u8 = 8;
const MAX_SITES: usize = 512;
const ROUTES: &[u8] = &[13];
const MAIL: &[u8] = &[14];
const NODE: &[u8] = &[15];
#[derive(Clone, PsszPack, PsszUnpack)]
struct Packet {
    peer: u64,
    data: Vec<u8>,
}
#[derive(Clone, PsszPack, PsszUnpack)]
struct Batch {
    peers: Vec<u64>,
    packets: Vec<Packet>,
}
#[derive(Clone, PsszPack, PsszUnpack)]
struct Ad {
    room: Hash,
    site: u64,
    #[psio(max = 8)]
    ports: Vec<Member>,
    until: u32,
    seq: u64,
    hops: u8,
}
#[derive(Clone, PsszPack, PsszUnpack)]
pub(super) struct Route {
    ad: Ad,
    via: u64,
}
#[derive(Clone, PsszPack, PsszUnpack)]
struct Local {
    site: u64,
    seq: u64,
    links: Vec<u64>,
    ads: Vec<Ad>,
}
#[derive(Clone, PsszPack, PsszUnpack)]
struct Message {
    room: Hash,
    site: u64,
    from: u64,
    packet: Signal,
    expires: u32,
    hops: u8,
}
#[derive(Clone, PsszPack, PsszUnpack)]
struct Frame {
    chain: Hash,
    version: u8,
    #[psio(max = 12)]
    ads: Vec<Ad>,
    #[psio(max = 8)]
    messages: Vec<Message>,
}
pub(super) fn valid_room(room: &str) -> bool {
    !room.is_empty()
        && room.len() <= 31
        && room
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}
fn topic(app: AccountNumber, room: &str) -> Hash {
    *sha256(&to_pssz(&(app, room)))
}
pub(super) fn routes(db: &KvHandle, now: u32) -> Vec<Route> {
    let mut all: Vec<Route> = kv_get_bytes(db, ROUTES)
        .map(|v| from_pssz(&v).unwrap())
        .unwrap_or_default();
    all.retain(|r| r.ad.until > now);
    all
}
pub(super) fn summary(paths: &[Route]) -> Vec<(Hash, u64, Vec<u64>)> {
    paths
        .iter()
        .filter(|r| !r.ad.ports.is_empty())
        .map(|r| {
            (
                r.ad.room,
                r.ad.site,
                r.ad.ports.iter().map(|m| m.id).collect(),
            )
        })
        .collect()
}
pub(super) fn bridge(
    paths: &[Route],
    site: u64,
    app: AccountNumber,
    room: &str,
    edges: &mut [Vec<Member>],
) {
    let key = topic(app, room);
    let mut sites: Vec<_> = paths
        .iter()
        .filter(|r| r.ad.room == key && !r.ad.ports.is_empty())
        .map(|r| (r.ad.site, r.ad.ports.as_slice()))
        .collect();
    sites.push((site, &[]));
    sites.sort_by_key(|(id, _)| *id);
    let pos = sites.iter().position(|s| s.0 == site).unwrap();
    let mut sizes: Vec<_> = sites.iter().map(|s| s.1.len()).collect();
    sizes[pos] = edges.len().min(graph::PORTS);
    for (a, other, b) in graph::bridges(sites.len(), pos, &sizes) {
        edges[a].push(sites[other].1[b].clone());
    }
}
fn pending(db: &KvHandle, now: u32) -> Vec<Message> {
    let mut mail: Vec<Message> = kv_get_bytes(db, MAIL)
        .map(|v| from_pssz(&v).unwrap())
        .unwrap_or_default();
    mail.retain(|m| m.expires > now);
    mail
}
pub(super) fn send(
    db: &KvHandle,
    all: &[Route],
    app: AccountNumber,
    room: &str,
    from: u64,
    s: &Signal,
    now: u32,
) {
    let room = topic(app, room);
    if let Some(r) = all
        .iter()
        .find(|r| r.ad.room == room && r.ad.ports.iter().any(|m| m.id == s.peer))
    {
        let mut q = pending(db, now);
        if q.len() < 64 {
            q.push(Message {
                room,
                site: r.ad.site,
                from,
                packet: s.clone(),
                expires: now + 12,
                hops: 0,
            });
            kv_put_bytes(db, MAIL, &to_pssz(&q));
        }
    }
}
struct Out {
    chain: Hash,
    packets: Vec<Packet>,
    total: usize,
    used: BTreeMap<u64, usize>,
}
impl Out {
    fn frame(&mut self, peer: u64, ads: Vec<Ad>, messages: Vec<Message>) -> bool {
        let data = to_pssz(&Frame {
            chain: self.chain,
            ads,
            version: 2,
            messages,
        });
        let size = data.len() + 40;
        let used = self.used.entry(peer).or_default();
        if size > 8192
            || self.total + size > 48800
            || *used + size > 15800
            || self.packets.len() >= 64
        {
            return false;
        }
        self.total += size;
        *used += size;
        self.packets.push(Packet { peer, data });
        true
    }
}
pub(super) fn tick(db: &KvHandle, now: u32, chain: Hash, data: &[u8]) -> Vec<u8> {
    let Ok(batch) = from_pssz::<Batch>(data) else {
        return vec![];
    };
    let leases = live(db);
    if batch.peers.is_empty() {
        kv_remove_bytes(db, ROUTES);
        kv_remove_bytes(db, MAIL);
        update(db, &leases, &[], 0);
        kv_remove_bytes(db, NODE);
        return to_pssz(&Vec::<Packet>::new());
    }
    let mut node: Local = kv_get_bytes(db, NODE)
        .map(|v| from_pssz(&v).unwrap())
        .unwrap_or_else(|| Local {
            site: batch.peers[0],
            seq: 0,
            links: vec![],
            ads: vec![],
        });
    let mut out = Out {
        chain,
        packets: vec![],
        total: 0,
        used: BTreeMap::new(),
    };
    let mut paths = routes(db, now);
    paths.retain(|r| batch.peers.contains(&r.via));
    let mut local: BTreeMap<Hash, Vec<Member>> = BTreeMap::new();
    for l in &leases {
        let group = local.entry(topic(l.app, &l.room)).or_default();
        if group.len() < graph::PORTS {
            group.push(l.member.clone());
        }
    }
    let mut news = BTreeSet::new();
    let mut ads = vec![];
    for (&room, list) in &mut local {
        if let Some(ad) = node
            .ads
            .iter()
            .find(|a| a.room == room && a.ports == *list && a.until > now + 18)
        {
            ads.push(ad.clone());
        } else {
            node.seq += 1;
            ads.push(Ad {
                room,
                site: node.site,
                ports: list.clone(),
                until: now + 24,
                seq: node.seq,
                hops: 0,
            });
            news.insert((room, node.site));
        }
    }
    // A withdrawal supersedes any cached roster through its original TTL.
    for a in &node.ads {
        if !local.contains_key(&a.room) && a.until > now {
            let mut gone = a.clone();
            if !a.ports.is_empty() {
                node.seq += 1;
                gone.seq = node.seq;
                gone.ports.clear();
                news.insert((a.room, node.site));
            }
            ads.push(gone);
        }
    }
    node.ads = ads;
    let mut mail = pending(db, now);
    for packet in batch.packets {
        let via = packet.peer;
        if !batch.peers.contains(&via) {
            continue;
        }
        let Ok(frame) = from_pssz::<Frame>(&packet.data) else {
            continue;
        };
        if frame.version != 2 || frame.chain != chain {
            continue;
        }
        for mut ad in frame.ads {
            if ad.site == node.site
                || ad.site == 0
                || ad.until <= now
                || ad.until > now + 26
                || ad.ports.iter().any(|m| {
                    m.id == 0
                        || m.key.len() != 33
                        || !matches!(m.key[0], 2 | 3)
                        || member_id(&m.key) != m.id
                })
                || ad.ports.iter().map(|m| m.id).collect::<BTreeSet<_>>().len() != ad.ports.len()
                || ad.hops >= MAX_HOPS
            {
                continue;
            }
            ad.hops += 1;
            let id = (ad.room, ad.site);
            if let Some(r) = paths.iter_mut().find(|r| (r.ad.room, r.ad.site) == id) {
                if ad.seq < r.ad.seq
                    || ad.until < r.ad.until
                    || (ad.seq == r.ad.seq
                        && (ad.hops >= r.ad.hops
                            || ad.ports != r.ad.ports
                            || ad.until != r.ad.until))
                {
                    continue;
                }
                r.ad = ad;
                r.via = via;
            } else if paths.len() < MAX_SITES {
                paths.push(Route { ad, via });
            } else {
                continue;
            }
            news.insert(id);
        }
        for mut m in frame.messages {
            if m.expires <= now
                || m.expires > now + 14
                || m.hops >= MAX_HOPS
                || m.from == m.packet.peer
                || !m.packet.description.starts_with("v=0\r\n")
                || m.packet.description.len() > 3800
            {
                continue;
            }
            m.hops += 1;
            if m.site == node.site {
                if let Some(l) = leases
                    .iter()
                    .find(|l| l.member.id == m.packet.peer && topic(l.app, &l.room) == m.room)
                {
                    if assigned(db, l.member.id, m.from)
                        && paths.iter().any(|r| {
                            r.ad.room == m.room && r.ad.ports.iter().any(|s| s.id == m.from)
                        })
                    {
                        signal(l, m.from, &m.packet)
                    }
                }
            } else if mail.len() < 64
                && paths
                    .iter()
                    .any(|r| r.ad.site == m.site && r.ad.room == m.room && r.via != via)
            {
                mail.push(m)
            }
        }
    }
    mail.retain(|m| {
        if let Some(r) = paths
            .iter()
            .find(|r| r.ad.site == m.site && r.ad.room == m.room)
        {
            !out.frame(r.via, vec![], vec![m.clone()])
        } else {
            false
        }
    });
    kv_put_bytes(db, MAIL, &to_pssz(&mail));
    // Send only changed routes, except for a snapshot on new links.
    for &via in &batch.peers {
        let fresh = !node.links.contains(&via);
        let update: Vec<_> = node
            .ads
            .iter()
            .chain(
                paths
                    .iter()
                    .filter(|r| r.via != via && r.ad.hops < MAX_HOPS)
                    .map(|r| &r.ad),
            )
            .filter(|a| fresh || news.contains(&(a.room, a.site)))
            .cloned()
            .collect();
        for chunk in update.chunks(12) {
            out.frame(via, chunk.to_vec(), vec![]);
        }
    }
    update(db, &leases, &paths, node.site);
    let mut next = None;
    let mut deadline = |seconds: u32| {
        next = Some(
            next.unwrap_or(u32::MAX)
                .min(seconds.saturating_sub(now).max(1)),
        );
    };
    for a in &node.ads {
        deadline(if a.ports.is_empty() {
            a.until
        } else {
            a.until.saturating_sub(18)
        });
    }
    for r in &paths {
        deadline(r.ad.until);
    }
    if !mail.is_empty() {
        wake(250)
    } else if let Some(delay) = next {
        wake(delay.saturating_mul(1000))
    }
    node.links = batch.peers;
    kv_put_bytes(db, NODE, &to_pssz(&node));
    kv_put_bytes(db, ROUTES, &to_pssz(&paths));
    to_pssz(&out.packets)
}
