//! The producers' client plugin: `producers`'s
//! `/client/client-plugin.wasm` (gofractally/psibase#2484). See the
//! interface (`producers-client-api`).
//!
//! - [`picture`]: what the plugin holds of the service for the signed-in
//!   account, read once and kept by the service's events; and the answer
//!   to a compiled query, from it or from the service.
//! - [`query`]: the root a compiled query is run over, with the query
//!   service's own fields and records ([`views`], that service's file,
//!   taken by its path).
//! - [`fill`]: the four queries the plugin itself asks of the service,
//!   compiled when this crate is built.
//!
//! WHO MAY CALL EACH METHOD
//!
//! | method                                   | the app's own view | another app's plugin                          |
//! |------------------------------------------|--------------------|-----------------------------------------------|
//! | `live`, `read`                           | every field        | every field but `decision`, `decisions`, `me` |
//! | `register`, `leave`, `take_key`,         | yes                | no                                            |
//! | `set_card`, `propose`, `vote`,           |                    |                                               |
//! | `withdraw`, `name_release`               |                    |                                               |
//!
//! "The app's own view": the request began in a view of the Producers
//! app and is sent by a view. No call is offered to another app that
//! changes anything, so nothing here asks the user on another app's
//! behalf: the page's own button is the consent.
//!
//! WHILE A DECIDED SET OF PRODUCERS WAITS to take over, what depends on
//! the set in force is asked of the service whole each time it is asked
//! for, with no timer and no read for a block that passed: the service
//! says when a set is decided and says nothing when it takes over. (The
//! interface's module `live` says which fields those are.)
//!
//! EVERY ACTION IS THE SERVICE'S TO JUDGE. What an account sends is read
//! here as the type the service declares for it (a value that is not of
//! that type goes nowhere) and held to the form the service's own
//! function holds it to (`Card::refused`, `Release::refused`); whether
//! the account may do it, and whether it can be done as things stand, is
//! said by the service when the transaction runs.

pub use producers_client_api as api;

/// The records of the query service's schema, declared once, there.
/// (Their members have the names the schema gives them.)
#[allow(non_snake_case)]
#[path = "../../query-service/src/views.rs"]
pub mod views;

pub mod fill;
pub mod picture;
pub mod query;

use api::ApiHandler;
use producers_core::{Card, Change, Release};
// The service's actions as the chain crate declares them: each one's
// name and the types of its arguments (held to the service's own by the
// chain crate's test of its declarations).
use psibase::services::producers::action_structs as action;
use psibase::Claim;
use psibase_client_plugin::{envelope, host, kind, live::Live, Error, Result};

struct Producers;

/// Whether the request began in a view of this app and is sent by a view.
fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new(api::live::OWN_VIEW));
    }
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(())
}

/// What the caller sent as the bytes of a `T`: the value, or why it is
/// none.
fn sent<T>(what: &str, bytes: &[u8]) -> Result<T>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    psio::from_pssz::<T>(bytes).map_err(|error| Error::new(format!("{what}: {error}")))
}

/// One action of `producers` in a transaction of the signed-in account:
/// what the host says became of it.
async fn one<A>(action: A) -> Result<host::Applied>
where
    A: psio::interface::Method + psio::pssz::PsszPack<psio::pssz::Pssz>,
{
    let mut transaction = host::transaction();
    transaction.add(A::NAME, psio::to_pssz(&action));
    transaction.submit().await
}

/// One answer of a live query.
async fn evaluate(query: &[u8], own_view: bool) -> Result<Live> {
    let answered = picture::answer(query, own_view).await?;
    Ok(Live {
        block: answered.block,
        // (Nothing of the account's own is shown ahead of the chain.)
        pending: false,
        followed: picture::followed(),
        answer: answered.answer,
    })
}

impl ApiHandler for Producers {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        picture::start();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        let own_view = own_view();
        // (Withdrawn: this task is dropped where it waits.)
        let changed = picture::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query, own_view)).await
    }

    async fn read(&self, query: Vec<u8>) -> Result<Vec<u8>> {
        Ok(picture::answer(&query, own_view()).await?.answer)
    }

    async fn register(&self, endpoint: String, claim: Vec<u8>, proof: Vec<u8>) -> Result<()> {
        own_view_only()?;
        let claim: Claim = sent("the key's claim", &claim)?;
        one(action::regCandidate {
            endpoint,
            claim,
            proof,
        })
        .await?;
        Ok(())
    }

    async fn leave(&self) -> Result<()> {
        own_view_only()?;
        one(action::unregCand {}).await?;
        Ok(())
    }

    async fn take_key(&self) -> Result<()> {
        own_view_only()?;
        one(action::takeKey {}).await?;
        Ok(())
    }

    async fn set_card(&self, card: Vec<u8>) -> Result<()> {
        own_view_only()?;
        let card: Card = sent("the card", &card)?;
        if let Some(why) = card.refused() {
            return Err(Error::new(why));
        }
        one(action::setCard { card }).await?;
        Ok(())
    }

    async fn propose(&self, change: Vec<u8>) -> Result<Option<u32>> {
        own_view_only()?;
        let change: Change = sent("the change", &change)?;
        let applied = one(action::propose { change }).await?;
        // The decision's number: what the action answered, where the
        // host says it.
        Ok(applied
            .answers
            .and_then(|answers| answers.into_iter().next())
            .and_then(|answer| psio::from_pssz::<u32>(&answer).ok()))
    }

    async fn vote(&self, id: u32, vote: u8) -> Result<()> {
        own_view_only()?;
        one(action::vote { id, vote }).await?;
        Ok(())
    }

    async fn withdraw(&self, id: u32) -> Result<()> {
        own_view_only()?;
        one(action::withdraw { id }).await?;
        Ok(())
    }

    async fn name_release(&self, release: Vec<u8>) -> Result<Vec<u8>> {
        own_view_only()?;
        let release: Release = sent("the release", &release)?;
        if let Some(why) = release.refused() {
            return Err(Error::new(why));
        }
        // (Its id is of what it says, by the one function that makes it.)
        let id = release.id().to_vec();
        one(action::nameRelease { release }).await?;
        Ok(id)
    }
}

/// The plugin as a newly loaded module has it: what a RELOAD does to its
/// memory. For a test that starts the plugin more than once in one
/// program.
#[doc(hidden)]
pub fn as_new() {
    picture::as_new();
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        // (The host's switch: say what is answered from the picture.)
        if let Some(taken) = client_picture::host_message(&m) {
            return taken;
        }
        api::api_dispatch(&Producers, &m.method, &m.body).await
    },
}
