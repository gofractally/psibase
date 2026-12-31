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
//! | `offer`, `keep`, `leave`, `take_key`,    | yes                | no                                            |
//! | `propose_account`, `propose_number`,     |                    |                                               |
//! | `propose_set`, `propose_upgrade`,        |                    |                                               |
//! | `vote`, `withdraw`, `name_release`       |                    |                                               |
//!
//! "The app's own view": the request began in a view of the Producers
//! app and is sent by a view. No call is offered to another app that
//! changes anything, so nothing here asks the user on another app's
//! behalf: the page's own button is the consent. That another app's
//! plugin reads the rest of the picture is meant: every field but
//! those three is answered alike to any account that is signed in, so
//! it tells the other app nothing of the user.
//!
//! WHILE A DECIDED SET OF PRODUCERS WAITS to take over, what depends on
//! the set in force is asked of the service whole each time it is asked
//! for, with no timer and no read for a block that passed: the service
//! says when a set is decided and says nothing when it takes over. (The
//! interface's module `live` says which fields those are.)
//!
//! EVERY ACTION IS THE SERVICE'S TO JUDGE. A view gives names, numbers
//! and what a person typed; the service's types are made of them here
//! (a value that cannot be one goes nowhere, and the caller is told why
//! in words) and held to the form the service's own function holds them
//! to (`Card::refused`, `Release::refused`); whether the account may do
//! it, and whether it can be done as things stand, is said by the
//! service when the transaction runs.

pub use producers_client_api as api;

/// The records of the query service's schema, declared once, there.
/// (Their members have the names the schema gives them.)
#[allow(non_snake_case)]
#[path = "../../query-service/src/views.rs"]
pub mod views;

pub mod fill;
pub mod picture;
pub mod query;

use api::{ApiHandler, KeyRead, Says};
use producers_core::{Card, Change, Release};
// The service's actions as the chain crate declares them: each one's
// name and the types of its arguments (held to the service's own by the
// chain crate's test of its declarations).
use psibase::services::producers::action_structs as action;
use psibase::services::producers::{MAX_CONTACT, MAX_ENDPOINT, MAX_OPERATOR, MAX_SET, MAX_SITE};
use psibase::{AccountNumber, Claim, MethodNumber};
use psibase_client_plugin::{envelope, host, kind, live::Live, Error, Result};
use psio::pssz::{BoundedList, BoundedString};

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
    transaction.add(
        const { MethodNumber::from_name(A::NAME) },
        psio::to_pssz(&action),
    );
    transaction.submit().await
}

/// Two actions of `producers` in one transaction of the signed-in
/// account, in this order.
async fn two<A, B>(first: A, second: B) -> Result<host::Applied>
where
    A: psio::interface::Method + psio::pssz::PsszPack<psio::pssz::Pssz>,
    B: psio::interface::Method + psio::pssz::PsszPack<psio::pssz::Pssz>,
{
    let mut transaction = host::transaction();
    transaction.add(
        const { MethodNumber::from_name(A::NAME) },
        psio::to_pssz(&first),
    );
    transaction.add(
        const { MethodNumber::from_name(B::NAME) },
        psio::to_pssz(&second),
    );
    transaction.submit().await
}

/// The account a view named.
fn account_named(name: &str) -> Result<AccountNumber> {
    match AccountNumber::from_exact(name) {
        Ok(account) if !name.is_empty() => Ok(account),
        _ => Err(Error::new(format!("`{name}` is not an account's name"))),
    }
}

/// What a person typed, as text of at most `MOST` bytes.
fn typed<const MOST: usize>(what: &str, text: String) -> Result<BoundedString<MOST>> {
    if text.len() > MOST {
        return Err(Error::new(format!("{what}: at most {MOST} bytes")));
    }
    Ok(BoundedString(text))
}

/// The card of what an account says of its node, as it typed it. What
/// is left empty says nothing: no country is `[0, 0]`, no version three
/// zeros, as the service keeps them.
fn card_of(says: Says) -> Result<Card> {
    const COUNTRY: &str = "a country is two capital letters";
    const VERSION: &str = "the node software's version is three numbers, as in 0.30.1";
    let country = match says.country.as_bytes() {
        [] => [0, 0],
        [first, second] => [*first, *second],
        _ => return Err(Error::new(COUNTRY)),
    };
    let mut software = [0u16; 3];
    if !says.software.is_empty() {
        let numbers: Vec<&str> = says.software.split('.').collect();
        if numbers.len() != 3 {
            return Err(Error::new(VERSION));
        }
        for (number, text) in software.iter_mut().zip(numbers) {
            let digits = !text.is_empty() && text.bytes().all(|sign| sign.is_ascii_digit());
            *number = match text.parse::<u16>() {
                Ok(number) if digits => number,
                _ => return Err(Error::new(VERSION)),
            };
        }
    }
    let card = Card {
        peer: typed::<MAX_ENDPOINT>("the peer address", says.peer)?,
        operator: typed::<MAX_OPERATOR>("who runs the node", says.operator)?,
        country,
        site: typed::<MAX_SITE>("the site", says.site)?,
        contact: typed::<MAX_CONTACT>("the contact", says.contact)?,
        software,
    };
    // (The service's own word on a card's form.)
    match card.refused() {
        Some(why) => Err(Error::new(why)),
        None => Ok(card),
    }
}

/// The change of `kind` that is about one account, if `kind` is one.
/// (The kind's number is the service's own, read off the change.)
fn change_of_account(kind: u8, account: AccountNumber) -> Option<Change> {
    [
        Change::Admit(account),
        Change::Remove(account),
        Change::Freeze(account),
        Change::Unfreeze(account),
    ]
    .into_iter()
    .find(|change| change.kind() == kind)
}

/// The change of `kind` that is one number, if `kind` is one.
fn change_of_number(kind: u8, value: u32) -> Result<Option<Change>> {
    // (The one kind whose number is smaller than the rest's.)
    if kind == Change::MaxProducers(0).kind() {
        return match u8::try_from(value) {
            Ok(most) => Ok(Some(Change::MaxProducers(most))),
            Err(_) => Err(Error::new(
                "the most producers a set may name is a number up to 255",
            )),
        };
    }
    Ok([
        Change::SnapshotInterval(value),
        Change::GoBack(value),
        Change::MaxBlockSize(value),
        Change::MaxCallDepth(value),
        Change::MaxServices(value),
        Change::MaxUiEvents(value),
    ]
    .into_iter()
    .find(|change| change.kind() == kind))
}

/// The text a node gives for a key it holds: its answer to
/// `POST /native/admin/keys/prove`, which `psibase prove-key` prints.
#[derive(Default, psio::JsonText)]
struct NodeText {
    account: AccountNumber,
    claim: Claim,
    digest: psibase::Checksum256,
    proof: Vec<u8>,
}

/// The key and the proof in `text`, for the signed-in account: read,
/// and held to that account and to itself. (That the proof is the
/// key's signature is the service's to check, by the key's own verify
/// service.)
fn read_node_text(text: &str) -> Result<(Claim, Vec<u8>)> {
    const NOT_IT: &str = "this is not the text a node gives for a key";
    let said: NodeText =
        psio::from_ijson(text.trim()).map_err(|error| Error::new(format!("{NOT_IT}: {error}")))?;
    let nobody = AccountNumber::new(0);
    if said.account == nobody
        || said.claim.names_no_code()
        || said.claim.rawData.is_empty()
        || said.proof.is_empty()
    {
        return Err(Error::new(format!(
            "{NOT_IT}: it names an account, a key and a proof"
        )));
    }
    let user = host::user();
    if said.account.to_string() != user {
        return Err(Error::new(format!(
            "this text was made for {}, and you are signed in as {user}: \
             make it on your node for {user}",
            said.account
        )));
    }
    if psibase::candidate_key_digest(said.account, &said.claim) != said.digest {
        return Err(Error::new(
            "this text does not hold together: copy it again, whole",
        ));
    }
    Ok((said.claim, said.proof))
}

/// The decision's number: what `propose` answered, where the host says
/// it.
async fn proposed(change: Change) -> Result<Option<u32>> {
    let applied = one(action::propose { change }).await?;
    Ok(applied
        .answers
        .and_then(|answers| answers.into_iter().next())
        .and_then(|answer| psio::from_pssz::<u32>(&answer).ok()))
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

    async fn offer(&self, endpoint: String, peer: String, text: String) -> Result<KeyRead> {
        own_view_only()?;
        let (claim, proof) = read_node_text(&text)?;
        let read = KeyRead {
            key_verifier: claim.verifier.to_vec(),
            key_id: psibase::sha256(&psio::to_pssz(&claim)).to_vec(),
        };
        let register = action::regCandidate {
            endpoint,
            claim,
            proof,
        };
        if peer.is_empty() {
            one(register).await?;
        } else {
            let card = card_of(Says {
                peer,
                ..Says::default()
            })?;
            two(register, action::setCard { card }).await?;
        }
        Ok(read)
    }

    async fn keep(
        &self,
        endpoint: String,
        key_verifier: Vec<u8>,
        key: Vec<u8>,
        says: Says,
    ) -> Result<()> {
        own_view_only()?;
        // The claim as the account's registration holds it: the hash of
        // the key's code, handed back as it was answered, and the key.
        // Nothing is read of the chain for it, and no account names the
        // code. (An offer without a key: the claim that names no code,
        // 32 zero bytes, which is also what nothing handed in is.)
        let verifier: psibase::Checksum256 = if key_verifier.is_empty() && key.is_empty() {
            Default::default()
        } else {
            key_verifier
                .try_into()
                .map_err(|_| Error::new("the code of a key is named by the 32 bytes of its hash"))?
        };
        let card = card_of(says)?;
        let register = action::regCandidate {
            endpoint,
            claim: Claim {
                verifier,
                rawData: key,
            },
            // (The same key again: the service asks no proof.)
            proof: Vec::new(),
        };
        two(register, action::setCard { card }).await?;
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

    async fn propose_account(&self, kind: u8, account: String) -> Result<Option<u32>> {
        own_view_only()?;
        // (The kind first: what is no such change has no account to name.)
        if change_of_account(kind, AccountNumber::new(0)).is_none() {
            return Err(Error::new(format!(
                "kind {kind} is not a change of one account"
            )));
        }
        let account = account_named(&account)?;
        let change = change_of_account(kind, account).expect("the kind is one of these");
        proposed(change).await
    }

    async fn propose_number(&self, kind: u8, value: u32) -> Result<Option<u32>> {
        own_view_only()?;
        match change_of_number(kind, value)? {
            Some(change) => proposed(change).await,
            None => Err(Error::new(format!(
                "kind {kind} is not a change of one number"
            ))),
        }
    }

    async fn propose_set(&self, bft: bool, producers: Vec<String>) -> Result<Option<u32>> {
        own_view_only()?;
        if producers.len() > MAX_SET {
            return Err(Error::new(format!(
                "a set names at most {MAX_SET} producers"
            )));
        }
        let mut set = Vec::with_capacity(producers.len());
        for name in &producers {
            set.push(account_named(name)?);
        }
        proposed(Change::Set {
            bft,
            producers: BoundedList(set),
        })
        .await
    }

    async fn propose_upgrade(&self, release: Vec<u8>) -> Result<Option<u32>> {
        own_view_only()?;
        let release: [u8; 32] = release
            .try_into()
            .map_err(|_| Error::new("a release's id is 32 bytes"))?;
        proposed(Change::Upgrade { release }).await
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
    contract: 4,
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
