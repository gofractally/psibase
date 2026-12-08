//! The relay service's queries (gofractally/psibase#2448; relay.md
//! "Interface of relay"). They are public and need no account: a carrier
//! and a page of another chain read them.

use psibase::Table;
use relay::tables::{ChainTable, Channel, CheckpointTable, DeliveredTable, InboxLimitTable, InboxTable, SentTable, WaitingTable};
use relay::DELIVERED_ROW;
use relay_core::{hex, unhex32, ChainId};

/// A registered channel, as a query shows it. Hashes are hex.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ChannelSeen {
    pub channel: String,
    pub chain: String,
    /// The consensusState the channel was registered with.
    pub start: String,
    pub name: String,
    /// The consensusState now held.
    pub consensus: String,
    pub changes: u32,
    pub endorsed: bool,
    /// The sending chain is crash-tolerant: a proof is the word of any one
    /// of its producers.
    pub any_one_producer: bool,
    /// Whether the producers were proven to descend from the chain id.
    pub descent_proven: bool,
    /// The lowest message number not delivered on this channel.
    pub next_seq: String,
}

/// The consensus held for a chain on one channel.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct KnownSet {
    pub channel: String,
    /// Hex: the consensusState held.
    pub consensus: String,
    /// Changes of producers followed.
    pub changes: u32,
}

fn chains_table() -> ChainTable {
    ChainTable::with_service(relay::SERVICE)
}

/// Whether message `seq` is marked delivered on the channel.
pub fn is_delivered(channel: &relay_core::ChannelId, seq: u64) -> bool {
    DeliveredTable::with_service(relay::SERVICE).get_index_pk().get(&(*channel, seq / DELIVERED_ROW)).is_some_and(|row| row.has(seq % DELIVERED_ROW))
}

/// The numbers from `first` on, below `below`, that are NOT marked
/// delivered on the channel: at most `most` of them, lowest first. What a
/// carrier has to carry, once it knows how many the other chain has sent.
pub fn not_delivered(channel: &relay_core::ChannelId, first: u64, below: u64, most: usize) -> Vec<u64> {
    let table = DeliveredTable::with_service(relay::SERVICE);
    let index = table.get_index_pk();
    let mut out = Vec::new();
    let mut seq = first;
    while seq < below && out.len() < most {
        let row = index.get(&(*channel, seq / DELIVERED_ROW));
        let end = ((seq / DELIVERED_ROW + 1) * DELIVERED_ROW).min(below);
        while seq < end && out.len() < most {
            if !row.as_ref().is_some_and(|row| row.has(seq % DELIVERED_ROW)) {
                out.push(seq);
            }
            seq += 1;
        }
    }
    out
}

/// The lowest number not marked delivered on the channel.
fn mark_of(channel: &Channel) -> u64 {
    let table = DeliveredTable::with_service(relay::SERVICE);
    let index = table.get_index_pk();
    let mut row = 0u64;
    loop {
        match index.get(&(channel.channel, row)) {
            None => return row * DELIVERED_ROW,
            Some(record) => {
                if let Some(at) = (0..DELIVERED_ROW).find(|at| !record.has(*at)) {
                    return row * DELIVERED_ROW + at;
                }
            }
        }
        row += 1;
    }
}

/// One message of a channel, for the service it is for: where it is.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct MessageSeen {
    /// "not-delivered": it has not been proven here. "waiting": it is in
    /// the service's inbox. "taken": it was delivered and the service
    /// has taken it.
    pub state: String,
    /// With "waiting": the service that sent it. Otherwise nothing: once
    /// taken, relay keeps nothing of a message but that it was delivered.
    pub from_service: Option<psibase::AccountNumber>,
    /// With "waiting": hex, the bytes as sent.
    pub payload: Option<String>,
}

/// One message of a channel, whichever service it is for.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct MessageAt {
    /// "not-delivered", "waiting" or "taken", as `MessageSeen`.
    pub state: String,
    /// With "waiting": the service it is for, the service that sent it,
    /// and its bytes (hex).
    pub to_service: Option<psibase::AccountNumber>,
    pub from_service: Option<psibase::AccountNumber>,
    pub payload: Option<String>,
}

/// A service's inbox on a channel: how full it is, and what waits.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct InboxSeen {
    /// Messages waiting there.
    pub waiting: u32,
    /// The most that may wait there. At it, a delivery for the service on
    /// this channel is left out until the service takes something.
    pub limit: u32,
    pub full: bool,
    /// The waiting messages from the number asked, lowest first: at most
    /// 50. Ask again from the last number plus one.
    pub messages: Vec<Waited>,
}

/// A message in the inbox, as a query shows it.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Waited {
    /// Decimal text.
    pub seq: String,
    pub from_service: psibase::AccountNumber,
    /// Hex: the bytes as sent.
    pub payload: String,
}

fn seen(channel: Channel) -> ChannelSeen {
    let next_seq = mark_of(&channel).to_string();
    ChannelSeen {
        channel: hex(&channel.channel),
        chain: hex(&channel.chain),
        start: hex(&channel.start),
        name: channel.name,
        consensus: hex(&channel.consensus),
        changes: channel.changes,
        endorsed: channel.endorsed,
        any_one_producer: channel.anyOneProducer,
        descent_proven: channel.descentProven,
        next_seq,
    }
}

pub fn channels() -> Vec<Channel> {
    chains_table().get_index_pk().iter().collect()
}

pub fn channels_of(chain: &ChainId) -> Vec<Channel> {
    chains_table().get_index_by_chain().range((*chain, [0u8; 32])..=(*chain, [0xffu8; 32])).collect()
}

/// THE CHANNEL A QUERY MEANS when it names a chain: the one named, else
/// the endorsed one, else the only one.
pub fn pick(chain: &ChainId, channel: Option<&str>) -> Result<Channel, String> {
    let all = channels_of(chain);
    if let Some(named) = channel {
        let id = unhex32(named).ok_or("a channel is 32 bytes of hex")?;
        return all.into_iter().find(|row| row.channel == id).ok_or_else(|| "there is no such channel of that chain".to_string());
    }
    if let Some(endorsed) = all.iter().find(|row| row.endorsed) {
        return Ok(endorsed.clone());
    }
    match all.len() {
        0 => Err("that chain is not registered".into()),
        1 => Ok(all.into_iter().next().unwrap()),
        _ => Err("that chain has several channels and none is endorsed: name one".into()),
    }
}

pub fn own_chain() -> ChainId {
    let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
    psibase::kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key()).unwrap().unwrap().chainId
}

#[psibase::service(name = "relay+1")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::*;

    struct Query;

    fn chain_of(hex: &str) -> async_graphql::Result<ChainId> {
        unhex32(hex).ok_or_else(|| async_graphql::Error::new("a chain id is 32 bytes of hex"))
    }

    fn picked(chain: &str, channel: &Option<String>) -> async_graphql::Result<Channel> {
        pick(&chain_of(chain)?, channel.as_deref()).map_err(async_graphql::Error::new)
    }

    #[Object]
    impl Query {
        /// This chain's id (hex): the id of its first block.
        async fn chain_id(&self) -> String {
            hex(&own_chain())
        }

        /// The registered channels.
        async fn chains(&self) -> Vec<ChannelSeen> {
            channels().into_iter().map(seen).collect()
        }

        /// The consensus held for a chain, and the count of changes
        /// followed. `channel`: see `pick`.
        async fn known_set(&self, chain: String, channel: Option<String>) -> async_graphql::Result<KnownSet> {
            let row = picked(&chain, &channel)?;
            Ok(KnownSet { channel: hex(&row.channel), consensus: hex(&row.consensus), changes: row.changes })
        }

        /// Whether that checkpoint's range root is held.
        async fn has_checkpoint(&self, chain: String, number: u32, channel: Option<String>) -> async_graphql::Result<bool> {
            let row = picked(&chain, &channel)?;
            Ok(CheckpointTable::with_service(relay::SERVICE).get_index_pk().get(&(row.channel, number)).is_some())
        }

        /// Whether the message has been delivered on the channel (hex):
        /// proven here once, whether it is still in the inbox or was
        /// taken. `seq` is a decimal number, as text.
        async fn delivered(&self, channel: String, seq: String) -> async_graphql::Result<bool> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq.parse().map_err(|_| async_graphql::Error::new("seq is a number"))?;
            Ok(is_delivered(&id, seq))
        }

        /// Whether the message was delivered on the channel and has been
        /// taken by `service`, the service it is for: delivered, and no
        /// longer in that service's inbox. (Asked with another service's
        /// name it says what is true of that name: a page asks for the
        /// service it knows the message is for.)
        async fn taken(&self, channel: String, service: AccountNumber, seq: String) -> async_graphql::Result<bool> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq.parse().map_err(|_| async_graphql::Error::new("seq is a number"))?;
            Ok(is_delivered(&id, seq) && InboxTable::with_service(relay::SERVICE).get_index_pk().get(&(id, service, seq)).is_none())
        }

        /// ONE MESSAGE, for the service it is for: not delivered, waiting
        /// in that service's inbox (with who sent it and its bytes), or
        /// taken. (Asked with another service's name, a delivered message
        /// reads as taken: a page asks for the service it knows the
        /// message is for.)
        async fn message(&self, channel: String, service: AccountNumber, seq: String) -> async_graphql::Result<MessageSeen> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq.parse().map_err(|_| async_graphql::Error::new("seq is a number"))?;
            let said = |state: &str| MessageSeen { state: state.to_string(), from_service: None, payload: None };
            if !is_delivered(&id, seq) {
                return Ok(said("not-delivered"));
            }
            Ok(match InboxTable::with_service(relay::SERVICE).get_index_pk().get(&(id, service, seq)) {
                Some(row) => MessageSeen { state: "waiting".to_string(), from_service: Some(row.fromService), payload: Some(hex(&row.payload)) },
                None => said("taken"),
            })
        }

        /// ONE MESSAGE, when the asker does not know which service it is
        /// for: not delivered, waiting (with the service it is for, who
        /// sent it and its bytes), or taken. The inboxes of the channel
        /// that hold something are looked through, at most 500 of them:
        /// beyond that it is refused, and `message` is asked with the
        /// service's name.
        async fn message_at(&self, channel: String, seq: String) -> async_graphql::Result<MessageAt> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq.parse().map_err(|_| async_graphql::Error::new("seq is a number"))?;
            let said = |state: &str| MessageAt { state: state.to_string(), to_service: None, from_service: None, payload: None };
            if !is_delivered(&id, seq) {
                return Ok(said("not-delivered"));
            }
            let inbox = InboxTable::with_service(relay::SERVICE);
            let inbox = inbox.get_index_pk();
            let mut looked = 0;
            for waiting in WaitingTable::with_service(relay::SERVICE).get_index_pk().range((id, AccountNumber::new(0))..=(id, AccountNumber::new(u64::MAX))) {
                if waiting.count == 0 {
                    continue;
                }
                looked += 1;
                if looked > 500 {
                    return Err(async_graphql::Error::new("more than 500 services have messages waiting on that channel: ask `message` with the service's name"));
                }
                if let Some(row) = inbox.get(&(id, waiting.toService, seq)) {
                    return Ok(MessageAt { state: "waiting".to_string(), to_service: Some(row.toService), from_service: Some(row.fromService), payload: Some(hex(&row.payload)) });
                }
            }
            Ok(said("taken"))
        }

        /// A SERVICE'S INBOX ON A CHANNEL: how many messages wait, the
        /// limit (a carrier asks before it pays for a delivery that would
        /// be left out; a page says "waiting: the receiver's inbox is
        /// full"), and the waiting messages from number `first` on.
        async fn inbox(&self, channel: String, service: AccountNumber, first: Option<String>) -> async_graphql::Result<InboxSeen> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let first: u64 = first.as_deref().unwrap_or("0").parse().map_err(|_| async_graphql::Error::new("first is a number"))?;
            let waiting = WaitingTable::with_service(relay::SERVICE).get_index_pk().get(&(id, service)).map_or(0, |row| row.count);
            let limit = InboxLimitTable::with_service(relay::SERVICE).get_index_pk().get(&service).map_or(relay::INBOX_LIMIT, |row| row.limit);
            let messages = InboxTable::with_service(relay::SERVICE)
                .get_index_pk()
                .range((id, service, first)..=(id, service, u64::MAX))
                .take(50)
                .map(|row| Waited { seq: row.seq.to_string(), from_service: row.fromService, payload: hex(&row.payload) })
                .collect();
            Ok(InboxSeen { waiting, limit, full: waiting >= limit, messages })
        }

        /// The numbers from `first` on, below `below`, not delivered on
        /// the channel, lowest first: at most 100. What a carrier has to
        /// carry: `below` is how many the other chain says it has sent.
        async fn not_delivered(&self, channel: String, first: Option<String>, below: String) -> async_graphql::Result<Vec<String>> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let first: u64 = first.as_deref().unwrap_or("0").parse().map_err(|_| async_graphql::Error::new("first is a number"))?;
            let below: u64 = below.parse().map_err(|_| async_graphql::Error::new("below is a number"))?;
            Ok(not_delivered(&id, first, below, 100).into_iter().map(|seq| seq.to_string()).collect())
        }

        /// The channel (hex) this chain's producers endorsed for a chain,
        /// if any.
        async fn endorsed(&self, chain: String) -> async_graphql::Result<Option<String>> {
            Ok(channels_of(&chain_of(&chain)?).into_iter().find(|row| row.endorsed).map(|row| hex(&row.channel)))
        }

        /// The first message number from that chain not delivered here
        /// (decimal text): what a carrier fetches next.
        async fn next_seq(&self, from_chain: String, channel: Option<String>) -> async_graphql::Result<String> {
            Ok(mark_of(&picked(&from_chain, &channel)?).to_string())
        }

        /// How many messages this chain has sent to that chain (decimal
        /// text): the numbers below it exist.
        async fn sent(&self, to_chain: String) -> async_graphql::Result<String> {
            let chain = chain_of(&to_chain)?;
            Ok(SentTable::with_service(relay::SERVICE).get_index_pk().get(&chain).map_or(0, |row| row.next).to_string())
        }
    }

    /// ANSWERED WITH NO SESSION (the `relay` account makes its host public
    /// at install). Nothing but these queries is served: no page, no file.
    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_graphql(&request, Query)
    }
}
