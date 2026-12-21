//! The relay's queries (`ethrelay+1`): the relay's state and the execution
//! headers it took last, as a page shows them.
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`). No query text
//! is parsed here: a client's host compiles it against the published
//! schema, and a tool that posts text to `/graphql` is answered by the
//! node's virtual door.
//!
//! WHO ASKS: the relay's own client plugin (../client-plugin), once, when
//! it keeps nothing; from then on the service SAYS its state each time it
//! changes and each header as it takes it (`ethrelay::ui::RelayUi`), and
//! nothing is read. Everything here is anybody's to read. Nothing here
//! writes.

#[psibase::service(name = "ethrelay+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use psibase::*;

    /// The relay: which Ethereum network it follows, the beacon block it
    /// holds as final, and how many execution headers it holds.
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::GraphqlObject,
    )]
    pub struct Relay {
        /// Which Ethereum network: its genesis validators root (64 hex
        /// digits).
        pub network: String,
        /// The slot of the finalized beacon block.
        pub slot: u64,
        /// That block's root (64 hex digits).
        pub root: String,
        /// That slot's time (seconds since 1970).
        pub time: u64,
        /// The sync-committee period the relay is in.
        pub period: u64,
        /// How many execution headers the relay holds.
        pub kept: u32,
        /// The most it holds: with that many held, each header taken
        /// puts the oldest taken out.
        pub capacity: u32,
        /// From this time of the chain's clock on (seconds since 1970)
        /// the relay is stale, until finality moves on: no proof counts.
        pub stale_at: u64,
        /// From this time on no finality update is taken: the finalized
        /// block is too old to trust what follows it.
        pub expires_at: u64,
        /// The relay is stopped: nothing is taken and no proof counts.
        pub paused: bool,
        /// Why it stopped, in the service's words; empty while it runs.
        pub reason: String,
    }

    /// An execution header the relay holds.
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::GraphqlObject,
    )]
    pub struct Header {
        /// The block's number.
        pub number: u64,
        /// The block's hash (64 hex digits).
        pub hash: String,
    }

    struct Query;

    #[psio::graphql_object]
    impl Query {
        /// The relay's state; null before the relay is set up. The same
        /// eleven figures the service says, whole, each time one of them
        /// changes (`RelayUi::State`).
        // (Another service's rows are not this one's to open: the relay
        // is ASKED, by the action that says what its event says.)
        fn relay(&self) -> Option<Relay> {
            let shown = ethrelay::Wrapper::call().shown()?;
            Some(Relay {
                network: shown.network,
                slot: shown.slot,
                root: shown.root,
                time: shown.time,
                period: shown.period,
                kept: shown.kept,
                capacity: shown.capacity,
                stale_at: shown.stale_at,
                expires_at: shown.expires_at,
                paused: shown.paused,
                reason: shown.reason,
            })
        }

        /// The execution headers the relay took last, the newest taken
        /// first: at most 100. The same two figures the service says of
        /// each header as it takes it (`RelayUi::Header`). Empty before
        /// the relay is set up.
        fn headers(&self) -> Vec<Header> {
            ethrelay::Wrapper::call()
                .shownHeaders(ethrelay::MAX_SHOWN_HEADERS)
                .into_iter()
                .map(|h| Header {
                    number: h.number,
                    hash: h.hash,
                })
                .collect()
        }
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_pql(&request, &Query)
    }
}
