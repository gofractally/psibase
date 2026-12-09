//! The relay service's queries (gofractally/psibase#2448; relay.md
//! "Interface of relay"). They are public and need no account: a carrier
//! and a page of another chain read them.

use psibase::Table;
use relay::tables::{BlockRootTable, ChainTable, Channel, CheckpointTable, ListenTable, ProcessedTable, SentTable, VoidedTable};
use relay_core::{hex, unhex32, ChainId};

/// A registered channel, as a query shows it. Hashes are hex.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ChannelSeen {
    pub channel: String,
    pub chain: String,
    /// The consensusState the channel was registered with.
    pub start: String,
    /// WHAT THE CHAIN CALLS ITSELF, as last proven on this channel, or
    /// nothing. Its own producers' word: attested, not unique. A page
    /// says "calls itself …", with `nameTime`.
    pub name: Option<String>,
    /// When the other chain emitted that name: seconds since 1970 by ITS
    /// clock, as decimal text. For "as of"; with no name, nothing.
    pub name_time: Option<String>,
    /// The serial of the name event it is from; 0 with no name. A proof
    /// of a higher one replaces the name.
    pub name_serial: u32,
    /// THE OTHER CHANNELS HERE THAT HOLD THE SAME NAME (hex), of any
    /// chain. Not empty: the name alone tells nothing apart, and a page
    /// shows the provider's address and the chain id with it.
    pub same_name: Vec<String>,
    /// The consensusState now held.
    pub consensus: String,
    pub changes: u32,
    pub endorsed: bool,
    /// The sending chain is crash-tolerant: a proof is the word of any one
    /// of its producers.
    pub any_one_producer: bool,
    /// Whether the producers were proven to descend from the chain id.
    pub descent_proven: bool,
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

/// One message of a chain, as this chain's relay holds it.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ProcessedSeen {
    /// It has been accepted or voided here, and the record is still kept
    /// (until its expiry and the void window have passed).
    pub processed: bool,
    /// It was voided here: kept for good.
    pub voided: bool,
    /// With `processed`: the message's expiry, seconds since 1970, as
    /// decimal text.
    pub expires: Option<String>,
}

/// A message voided here.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct VoidedSeen {
    /// Hex: the channel it was voided on.
    pub channel: String,
    /// Decimal text.
    pub seq: String,
    /// The service that sent it, on the channel's chain.
    pub from_service: psibase::AccountNumber,
    /// Hex.
    pub body_hash: String,
}

/// The times relay goes by.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Times {
    /// This chain's block time now, seconds since 1970, as decimal text:
    /// the clock a message is accepted or voided by here.
    pub now: String,
    /// Seconds after a message's expiry in which it can be voided.
    pub void_window: u32,
    /// The most days a message may live.
    pub max_days: u32,
    /// Seconds a sending chain keeps a proof beyond the expiry and the
    /// void window.
    pub clock_margin: u32,
}

fn seen(channel: Channel) -> ChannelSeen {
    let named = !channel.name.is_empty();
    let same_name = if named { channels().into_iter().filter(|other| other.channel != channel.channel && other.name == channel.name).map(|other| hex(&other.channel)).collect() } else { Vec::new() };
    ChannelSeen {
        channel: hex(&channel.channel),
        chain: hex(&channel.chain),
        start: hex(&channel.start),
        name: named.then(|| channel.name.clone()),
        name_time: named.then(|| channel.nameTime.to_string()),
        name_serial: channel.nameSerial,
        same_name,
        consensus: hex(&channel.consensus),
        changes: channel.changes,
        endorsed: channel.endorsed,
        any_one_producer: channel.anyOneProducer,
        descent_proven: channel.descentProven,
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

        /// Whether that block's own event root is held (it was proven
        /// by the block's finality, not by a checkpoint).
        async fn has_block_root(&self, chain: String, number: u32, channel: Option<String>) -> async_graphql::Result<bool> {
            let row = picked(&chain, &channel)?;
            Ok(BlockRootTable::with_service(relay::SERVICE).get_index_pk().get(&(row.channel, number)).is_some())
        }

        /// One message on a channel (hex), by its number (decimal text):
        /// whether it has been processed there, and whether it was
        /// voided. The channel is the one its service listens on: a
        /// message counts on no other. `expires` (decimal text): the
        /// message's expiry, from its record: with it the record is
        /// read directly. WITHOUT IT the records are looked through, at
        /// most 5,000 of them, and beyond that it is refused: give the
        /// expiry. (`voided` needs neither.)
        async fn processed(&self, channel: String, seq: String, expires: Option<String>) -> async_graphql::Result<ProcessedSeen> {
            let chain = unhex32(&channel).ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq.parse().map_err(|_| async_graphql::Error::new("seq is a number"))?;
            let table = ProcessedTable::with_service(relay::SERVICE);
            let record = match expires {
                Some(expires) => {
                    let expires: i64 = expires.parse().map_err(|_| async_graphql::Error::new("expires is a number"))?;
                    table.get_index_pk().get(&(expires, chain, seq))
                }
                None => {
                    let mut found = None;
                    for (looked, row) in table.get_index_pk().iter().enumerate() {
                        if looked == 5000 {
                            return Err(async_graphql::Error::new("more than 5,000 records are kept: give the message's expiry"));
                        }
                        if row.channel == chain && row.seq == seq {
                            found = Some(row);
                            break;
                        }
                    }
                    found
                }
            };
            let voided = VoidedTable::with_service(relay::SERVICE).get_index_pk().get(&(chain, seq)).is_some();
            Ok(ProcessedSeen { processed: record.is_some(), voided, expires: record.map(|row| row.expires.to_string()) })
        }

        /// THE MESSAGES VOIDED HERE of a chain (hex), on any of its
        /// channels: each one's number, who sent it and its body hash.
        /// What a notice's body is rebuilt from: the pssz of
        /// `Voided { seq, bodyHash }`, whose SHA-256 is the notice's
        /// `bodyHash`. At most 500, lowest channel and number first.
        async fn voided(&self, chain: String) -> async_graphql::Result<Vec<VoidedSeen>> {
            let chain = chain_of(&chain)?;
            let table = VoidedTable::with_service(relay::SERVICE);
            let mut out = Vec::new();
            for channel in channels_of(&chain) {
                for row in table.get_index_pk().range((channel.channel, 0)..=(channel.channel, u64::MAX)) {
                    if out.len() == 500 {
                        return Ok(out);
                    }
                    out.push(VoidedSeen { channel: hex(&row.channel), seq: row.seq.to_string(), from_service: row.fromService, body_hash: hex(&row.bodyHash) });
                }
            }
            Ok(out)
        }

        /// The channel (hex) a service listens on for a chain, if it has
        /// declared one: the one channel on which a message of that chain
        /// for it is accepted or voided.
        async fn listening(&self, service: AccountNumber, chain: String) -> async_graphql::Result<Option<String>> {
            let chain = chain_of(&chain)?;
            Ok(ListenTable::with_service(relay::SERVICE).get_index_pk().get(&(service, chain)).map(|row| hex(&row.channel)))
        }

        /// This chain's block time and relay's fixed times.
        async fn times(&self) -> Times {
            let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
            let now = psibase::kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key()).unwrap().unwrap().current.time.floor::<psio::time::Seconds>().ticks();
            Times { now: now.to_string(), void_window: relay::VOID_WINDOW as u32, max_days: relay::MAX_DAYS as u32, clock_margin: relay::CLOCK_MARGIN as u32 }
        }

        /// The channel (hex) this chain's producers endorsed for a chain,
        /// if any.
        async fn endorsed(&self, chain: String) -> async_graphql::Result<Option<String>> {
            Ok(channels_of(&chain_of(&chain)?).into_iter().find(|row| row.endorsed).map(|row| hex(&row.channel)))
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
