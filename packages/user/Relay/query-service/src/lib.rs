//! The relay service's queries (gofractally/psibase#2448; relay.md
//! "Interface of relay"). They are public and need no account: a carrier
//! and a page of another chain read them.

use psibase::Table;
use relay::tables::{ChainTable, Channel, CheckpointTable, DeliveredTable, SentTable};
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
    pub endpoints: Vec<String>,
    pub registrant: psibase::AccountNumber,
    /// The first message number not delivered on this channel.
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

fn mark_of(channel: &Channel) -> u64 {
    DeliveredTable::with_service(relay::SERVICE).get_index_pk().get(&channel.channel).map_or(0, |row| row.mark)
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
        endpoints: channel.endpoints,
        registrant: channel.registrant,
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

        /// Whether the message has been delivered on the channel (hex).
        /// `seq` is a decimal number, as text.
        async fn delivered(&self, channel: String, seq: String) -> async_graphql::Result<bool> {
            let id = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq.parse().map_err(|_| async_graphql::Error::new("seq is a number"))?;
            Ok(DeliveredTable::with_service(relay::SERVICE).get_index_pk().get(&id).is_some_and(|record| record.has(seq)))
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
