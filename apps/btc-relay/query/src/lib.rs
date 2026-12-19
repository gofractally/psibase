//! The relay's queries (`btcrelay+1`): the relay's state and the newest
//! blocks of its chain, as a page shows them.
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`). No query text
//! is parsed here: a client's host compiles it against the published
//! schema, and a tool that posts text to `/graphql` is answered by the
//! node's virtual door.
//!
//! WHO ASKS: the relay's own client plugin (../client-plugin), once, when
//! it keeps nothing; from then on the service SAYS its state each time it
//! changes and each block as it takes it (`btcrelay::ui::RelayUi`), and
//! nothing is read. Everything here
//! is anybody's to read.

#[psibase::service(name = "btcrelay+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use psibase::*;

    /// The relay: which Bitcoin network it follows, the newest block of
    /// the chain it selected, and what a proof needs.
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
        /// The Bitcoin network it follows: `bitcoin`, `signet` or `regtest`.
        pub network: String,
        /// The height of the newest block of the chain the relay selected.
        pub height: u32,
        /// That block's own time, as its header says it (seconds since 1970).
        pub time: u32,
        /// The confirmations a block needs before a proof in it counts.
        pub required: u32,
        /// The trusted block's height: the first a proof may name.
        pub first: u32,
        /// The relay is stopped: no header is taken and no proof counts.
        pub paused: bool,
        /// Why it stopped, in the service's words; empty while it runs.
        pub reason: String,
    }

    /// A block of the chain the relay selected.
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
        pub height: u32,
        /// The block's hash as Bitcoin shows it.
        pub id: String,
        /// The block's own time, as its header says it (seconds since 1970).
        pub time: u32,
    }

    struct Query;

    #[psio::graphql_object]
    impl Query {
        /// The relay's state; null before the relay is set up. The same
        /// seven figures the service says, whole, each time one of them
        /// changes (`RelayUi::State`).
        // (Another service's rows are not this one's to open: the relay
        // is ASKED, by the action that says what its event says.)
        fn relay(&self) -> Option<Relay> {
            let shown = btcrelay::Wrapper::call().shown()?;
            Some(Relay {
                network: shown.network,
                height: shown.height,
                time: shown.time,
                required: shown.required,
                first: shown.first,
                paused: shown.paused,
                reason: shown.reason,
            })
        }

        /// The newest blocks of the chain the relay selected, newest
        /// first: at most 100. The same three figures the service says
        /// of each block as it takes it (`RelayUi::Header`). Empty before
        /// the relay is set up.
        fn headers(&self) -> Vec<Header> {
            btcrelay::Wrapper::call()
                .shownHeaders(btcrelay::MAX_SHOWN_HEADERS)
                .into_iter()
                .map(|h| Header {
                    height: h.height,
                    id: h.id,
                    time: h.time,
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
