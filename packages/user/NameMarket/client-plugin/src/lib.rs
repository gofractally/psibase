//! The name market's client plugin: `namemarket`'s `/client/client-plugin.wasm`.
//!
//! It holds THE PICTURE of the market (`picture`: the sale token, the
//! lengths on sale and their prices, the names it knows are taken) in its
//! own memory, read once by one subscription and kept current by the
//! service's UI events, and answers compiled queries from it with the
//! dispatcher the query service uses; a query that selects what is not
//! held goes to the query service whole.
//!
//! Its own reads (`offer`, `buy`) are compiled queries too, asked the same
//! way: of the picture first. Nothing here is GraphQL text sent to the
//! node, and no answer is JSON: a query is compiled against this plugin's
//! own root (the schema it shares with the query service) and its answer
//! is read as the PSSZ it is.
//!
//! What it adds to a transaction are actions of the market only (the
//! broker writes the service). A PAYMENT is asked of the wallet's plugin
//! (`request_payment`): the wallet decides whether the person must be
//! asked, asks in its own view, and adds its own transfer; this plugin
//! never builds or describes it.

pub use namemarket_client_api as api;
pub mod picture;

use api::{ApiHandler, Done, Offer, TokenLabel};
use name_market::ui::NameMarketUi;
use name_market::Wrapper as Service;
use picture::Held;
use psibase::services::token_types::Quantity;
use psibase::{ServiceWrapper, UiEvents};
use psibase_client_plugin::{self as pcp, envelope, host, kind, Error, Remote, Result, Signal};
use std::cell::RefCell;

struct NameMarket;

/// The wallet's plugin's methods this one calls, declared here so that
/// this crate does not link the wallet's: a method is its name and its
/// packed arguments.
mod others {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Wallet = "tokens" {
            fn token(id: u32) -> Option<tokens_client_api::TokenInfo>;
            fn request_payment(tx: u64, token: u32, amount: String, from: tokens_client_api::Address, to: tokens_client_api::Address, memo: String, standing: Option<tokens_client_api::Limits>, back: String) -> bool;
        }
    }
}

/// The wallet's app.
const WALLET: &str = "tokens";

// ---------------------------------------------------------------------
// The queries: compiled here, against this plugin's own root

/// The compiled queries this plugin asks, and how each answer is read.
pub mod queries {
    use super::picture;
    use psibase_client_plugin::{Error, Result};

    /// Everything the picture holds of the market's own state.
    pub const MARKET: &str =
        "query { saleToken salePrecision lengths { length price priceUnits priceNftId } }";

    /// The answer to [`MARKET`]: the members it selects, in order.
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    pub struct Market {
        pub sale_token: u32,
        pub sale_precision: u8,
        pub lengths: Vec<Length>,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    pub struct Length {
        pub length: u8,
        pub price: String,
        pub price_units: u64,
        pub price_nft_id: u32,
    }

    /// What the market says of `name`, which is an account name's text
    /// (letters, digits and `-`: nothing that could end the query's text).
    pub fn quote(name: &str) -> String {
        debug_assert!(psibase::is_account_name(name));
        format!(
            "query {{ quote(name: \"{name}\") {{ free taken forSale problem price priceUnits tokenId }} }}"
        )
    }

    /// The answer to [`quote`].
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    pub struct Quoted {
        pub quote: Quote,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    pub struct Quote {
        pub free: bool,
        pub taken: bool,
        pub for_sale: bool,
        pub problem: String,
        pub price: String,
        pub price_units: u64,
        pub token_id: u32,
    }

    /// `text` compiled against this plugin's root, which has the query
    /// service's schema: the body a client posts to the service's `/pql`.
    pub fn compile(text: &str) -> Result<Vec<u8>> {
        let schema = psio::graphql::schema_of::<picture::Query>()
            .map_err(|e| Error::new(format!("the name market's schema: {e:?}")))?;
        let query = psio::graphql::Query::new(
            &schema,
            text,
            None,
            &psio::graphql::Variables::default(),
            None,
        )
        .map_err(|e| Error::new(format!("a query of the name market: {}", e.message)))?;
        psio::graphql::service::request(&query).map_err(Error::new)
    }

    /// The data of an answer (`psio::graphql::service`: 0, the data's
    /// length, the data, the field errors), read as the record the query
    /// selects. An answer that is a refusal fails with its words.
    pub fn read<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        answer: &[u8],
    ) -> Result<T> {
        const CHANGED: &str =
            "the name market's queries have changed since this page was loaded: load it again";
        match answer.split_first() {
            Some((0, rest)) => {
                let (length, rest) = rest
                    .split_first_chunk::<4>()
                    .ok_or_else(|| Error::new("the name market's answer is cut short"))?;
                let data = rest
                    .get(..u32::from_le_bytes(*length) as usize)
                    .ok_or_else(|| Error::new("the name market's answer is cut short"))?;
                psio::from_pssz::<T>(data).map_err(|_| Error::new(CHANGED))
            }
            Some((1, why)) => Err(Error::new(String::from_utf8_lossy(why).into_owned())),
            Some((&psio::graphql::service::OTHER_SCHEMA, _)) => Err(Error::new(CHANGED)),
            _ => Err(Error::new("the name market did not answer")),
        }
    }
}

// ---------------------------------------------------------------------
// The state: the picture, and the one subscription that keeps it

#[derive(Default)]
struct State {
    started: bool,
    /// The picture, while it is live: read, and followed by the service's
    /// events without a break. `None` before the first answer and after
    /// the subscription ended.
    held: Option<Held>,
    /// The block the picture is at.
    block: u32,
    /// The subscription ended, and why: nothing is answered from memory
    /// from then on.
    ended: Option<String>,
    /// Announced when the subscription was answered, and when it ended.
    settled: Signal,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// The state as a newly loaded module has it: what a RELOAD of the plugin
/// does to it. For a test that starts the plugin more than once in one
/// program.
#[doc(hidden)]
pub fn as_new() {
    client_picture::as_new();
    STATE.with(|state| *state.borrow_mut() = State::default());
}

/// ONE subscription, for as long as this instance lives: the market's
/// state as of a block, then the service's events block by block.
///
/// When it ends (the connection dropped, the chain switched forks, the
/// node sends no events) the picture can no longer be trusted, and it is
/// let go of: every query then goes to the query service. Nothing is
/// repaired here and nothing subscribes again: a break is the HOST's to
/// answer with a fresh instance of this plugin.
async fn follow() -> Result<()> {
    let reason = match follow_to_the_end().await {
        Ok(reason) => reason,
        Err(error) => error.to_string(),
    };
    pcp::log(&format!("the name market's picture is let go of: {reason}"));
    let settled = STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.held = None;
        state.ended = Some(reason);
        state.settled.clone()
    });
    settled.notify_all();
    Ok(())
}

async fn follow_to_the_end() -> Result<String> {
    let mut updates = host::subscribe_pql(queries::compile(queries::MARKET)?);
    while let Some(update) = updates.next().await {
        let update = match update {
            Ok(update) => update,
            Err(error) => return Ok(error.to_string()),
        };
        let settled = match &update.answer {
            Some(answer) => {
                let market: queries::Market = queries::read(answer)?;
                let mut held = Held::default();
                held.token = market.sale_token;
                held.precision = market.sale_precision;
                for row in market.lengths {
                    held.lengths.insert(
                        row.length,
                        picture::OnSale {
                            price: row.price_units,
                            nft_id: row.price_nft_id,
                        },
                    );
                }
                STATE.with(|state| {
                    let mut state = state.borrow_mut();
                    state.held = Some(held);
                    state.block = update.block;
                    Some(state.settled.clone())
                })
            }
            None => STATE.with(|state| {
                let mut state = state.borrow_mut();
                let state = &mut *state;
                let Some(held) = state.held.as_mut() else {
                    return None;
                };
                // The events of a block, in the order they were emitted.
                // One this plugin does not know (a newer service's) is
                // passed over: what it reports is no field held here.
                for body in &update.events {
                    if let Some((_, index, data)) = event_wire::unpack_body(body) {
                        if let Some(event) = NameMarketUi::decode(1u64 << index, data) {
                            held.apply(event);
                        }
                    }
                }
                state.block = state.block.max(update.block);
                None
            }),
        };
        if let Some(settled) = settled {
            settled.notify_all();
        }
    }
    Ok("the subscription ended".to_string())
}

/// From `login`: starts the task that keeps the picture. Once.
fn start() {
    let first = STATE.with(|state| !std::mem::replace(&mut state.borrow_mut().started, true));
    if first {
        pcp::spawn(follow());
    }
}

/// Returns once the subscription was answered, or ended.
async fn settled() {
    loop {
        let waiting = STATE.with(|state| {
            let state = state.borrow();
            (state.held.is_none() && state.ended.is_none()).then(|| state.settled.wait())
        });
        match waiting {
            Some(waiting) => waiting.await,
            None => return,
        }
    }
}

/// A COMPILED QUERY, answered from the picture or, if the picture does not
/// hold all it selects, by the query service: the whole query, as it is.
async fn answer(query: Vec<u8>) -> Result<Vec<u8>> {
    settled().await;
    let local = STATE.with(|state| {
        let state = state.borrow();
        state
            .held
            .as_ref()
            .and_then(|held| picture::answer(held, &query, state.block))
    });
    match local {
        Some(answer) => Ok(answer),
        None => host::query_as(host::PQL, query).await,
    }
}

/// The market's own state, from the picture while it is live.
async fn market() -> Result<queries::Market> {
    queries::read(&answer(queries::compile(queries::MARKET)?).await?)
}

/// What the market says of `name` (an account name's text). A name the
/// answer says is taken is known to be from then on.
async fn quote(name: &str) -> Result<queries::Quote> {
    let said: queries::Quoted =
        queries::read(&answer(queries::compile(&queries::quote(name))?).await?)?;
    if said.quote.taken {
        STATE.with(|state| {
            if let Some(held) = state.borrow_mut().held.as_mut() {
                held.taken(name);
            }
        });
    }
    Ok(said.quote)
}

// ---------------------------------------------------------------------
// The words every view shows: worked out here, once, so that the page and
// the terminal cannot differ.

pub mod words {
    use super::api::{offer, Offer, TokenLabel};
    use super::queries::Quote;

    /// A name as a person typed it, as an account has it.
    pub fn typed(text: &str) -> String {
        text.trim().to_ascii_lowercase()
    }

    pub const NOT_A_NAME: &str = "An account name has 1 to 24 characters: lower-case letters, digits and hyphens. It begins with a letter and does not end with a hyphen.";
    pub const FREE: &str = "This name is free: it needs no purchase. Anybody can register it.";
    pub const TAKEN: &str = "This name is taken. Try another.";
    pub const NOT_YET: &str = "Names are not sold on this network yet.";
    pub const SIGN_IN: &str = "Sign in to buy a name.";
    pub const DECLINED: &str = "You declined the payment in your wallet. Nothing was bought.";
    pub const BOUGHT: &str = "It is registered, and your account owns it.";

    /// What is shown of a name, from the market's quote of it and the
    /// token it is paid in (as the wallet calls it).
    pub fn offer_of(name: &str, quote: &Quote, paid_in: Option<TokenLabel>) -> Offer {
        let plain = |state: &str, says: &str| Offer {
            name: name.to_string(),
            state: state.to_string(),
            says: says.to_string(),
            ..Offer::default()
        };
        if quote.taken {
            return plain(offer::TAKEN, TAKEN);
        }
        if quote.free {
            return plain(offer::FREE, FREE);
        }
        let Some(paid_in) = paid_in.filter(|_| quote.for_sale) else {
            // (The market's own sentence: reserved, or its length not on sale.)
            return plain(
                offer::NOT_SOLD,
                if quote.token_id == 0 {
                    NOT_YET
                } else {
                    &quote.problem
                },
            );
        };
        Offer {
            name: name.to_string(),
            state: offer::FOR_SALE.to_string(),
            says: format!(
                "This name is for sale for {} {}.",
                quote.price, paid_in.label
            ),
            price: quote.price.clone(),
            price_units: quote.price_units,
            paid_in,
        }
    }

    pub fn price_rose(price: &str, token: &str) -> String {
        format!("The price went up to {price} {token} while you were deciding. Look at it again.")
    }

    pub fn not_sold_at(length: usize) -> String {
        format!("Names of {length} characters are not sold now.")
    }
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::new(format!("not-signed-in: {}", words::SIGN_IN)));
    }
    Ok(user)
}

/// This app's own view, and nobody else: the commands.
fn own_view() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the name market's own view"))
}

/// How the wallet calls a token: its plugin's own label (the one rule for
/// every view) and the note that stands beside it on request. Where the
/// wallet cannot be asked, the token's number.
async fn called(id: u32) -> TokenLabel {
    match others::wallet::Proxy(Remote::new(WALLET)).token(id).await {
        Ok(Some(info)) => TokenLabel {
            id,
            label: info.label(),
            note: info.label_note().to_string(),
        },
        _ => TokenLabel {
            id,
            label: format!("#{id}"),
            note: String::new(),
        },
    }
}

/// Where a buyer's payment goes: what this service holds for them.
fn paid_into(user: &str) -> tokens_client_api::Address {
    tokens_client_api::Address::held(host::service(), user, api::PAYMENT)
}

/// A refusal of the chain's, as a person reads it.
fn plain(error: Error) -> Error {
    let text = error.text();
    for (has, says) in [
        ("that name is taken", words::TAKEN),
        ("that name is free", words::FREE),
        (
            "names of that length are not for sale",
            "Names of this length are not sold now.",
        ),
        (
            "more than the",
            "The price went up while you were deciding. Look at it again.",
        ),
    ] {
        if text.contains(has) {
            return Error::of(error.kind(), says);
        }
    }
    error
}

impl ApiHandler for NameMarket {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        start();
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        use pcp::card::{self, Card};
        if !card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = Card {
            title: "Name Market".to_string(),
            lines: vec!["Account names without a digit, or shorter than four".to_string()],
            ..Card::default()
        };
        // (From what is held: a card asks the node nothing.)
        let on_sale = STATE.with(|state| state.borrow().held.as_ref().map(|h| h.lengths.len()));
        if let Some(count @ 1..) = on_sale {
            card.lines.push(format!("{count} lengths of name on sale"));
        }
        Ok(card)
    }

    async fn pql(&self, query: Vec<u8>) -> Result<Vec<u8>> {
        answer(query).await
    }

    async fn offer(&self, text: String) -> Result<Offer> {
        let name = words::typed(&text);
        if !psibase::is_account_name(&name) {
            return Ok(Offer {
                name,
                state: api::offer::NOT_A_NAME.to_string(),
                says: words::NOT_A_NAME.to_string(),
                ..Offer::default()
            });
        }
        let quote = quote(&name).await?;
        let paid_in = match quote.token_id {
            0 => None,
            id if quote.for_sale => Some(called(id).await),
            _ => None,
        };
        Ok(words::offer_of(&name, &quote, paid_in))
    }

    async fn buy(&self, text: String, max_price: u64, back: String) -> Result<Done> {
        own_view()?;
        let user = signed_in()?;
        let name = words::typed(&text);
        if let Some(why) = name_market::not_sold(&name) {
            return Err(Error::new(match why {
                why if why.contains("free") => words::FREE,
                why if why.contains("x-") => "Names beginning with x- are reserved.",
                _ => words::NOT_A_NAME,
            }));
        }
        // What the market holds for sale, from the picture: nothing is
        // asked of the node again before the purchase. Whether the name is
        // still nobody's is the chain's to say when the transaction runs.
        let market = market().await?;
        if market.sale_token == 0 {
            return Err(Error::new(words::NOT_YET));
        }
        let Some(length) = market
            .lengths
            .iter()
            .find(|row| usize::from(row.length) == name.len())
        else {
            return Err(Error::new(words::not_sold_at(name.len())));
        };
        let token = called(market.sale_token).await;
        // Said before anything is asked of the wallet, so that nobody
        // approves a payment that cannot buy.
        if length.price_units > max_price {
            return Err(Error::new(words::price_rose(&length.price, &token.label)));
        }
        let most = psibase::services::token_types::Precision::new(market.sale_precision)
            .map(|precision| {
                psibase::services::token_types::Decimal::new(max_price.into(), precision)
                    .to_string()
            })
            .map_err(|_| Error::new("the sale token's decimal places are not a precision"))?;
        let tx = host::open_transaction().await?;
        // THE PAYMENT IS THE WALLET'S: asked for, never built here. The
        // wallet adds its own transfer when the person allowed it; until
        // then it refuses with `needs-user`, which goes up as it is.
        let asked = others::wallet::Proxy(Remote::new(WALLET).timeout(0))
            .request_payment(
                tx.handle(),
                market.sale_token,
                most,
                tokens_client_api::Address::default(),
                paid_into(&user),
                "account name".to_string(),
                None,
                back,
            )
            .await;
        match asked {
            Ok(true) => {}
            Ok(false) => {
                tx.drop().await?;
                return Err(Error::of(kind::DECLINED, words::DECLINED));
            }
            Err(error) => {
                tx.drop().await?;
                return Err(error);
            }
        }
        // The market's one action: it sells the name and registers it as
        // an account the buyer owns.
        let action = Service::pack().buyAccount(name.clone(), Quantity::new(max_price));
        tx.add(action.method.to_string(), action.rawData.to_vec())
            .await?;
        let applied = tx.submit().await.map_err(plain)?;
        Ok(Done {
            name,
            text: words::BOUGHT.to_string(),
            block: applied.block.as_ref().map_or(0, |block| block.number),
        })
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        // (The host's switch: say what is answered from the picture.)
        if let Some(taken) = client_picture::host_message(&m) {
            return taken;
        }
        api::api_dispatch(&NameMarket, &m.method, &m.body).await
    },
}
