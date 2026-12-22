//! The `psi` service's client plugin: `psi`'s `/client/client-plugin.wasm`.
//!
//! It is the store of psi's views. What it reads of the chain it asks of
//! its own service once and keeps in its own memory (`picture`), kept
//! current by the service's UI events; it answers a live query (`live`,
//! the schema of `query`) from that, again whenever what the query selects
//! changes. What the person holds at psi it asks of the wallet's plugin,
//! live (`wallet`). An intent is one transaction; the person's own
//! transfer in or out is the wallet's action in it, asked of the wallet's
//! plugin (`through_wallet`, `paid_home`), never built here.
//!
//! WHO MAY CALL: every method is for psi's own view (the request began in
//! a view of this app and is sent by a view). Anybody else is refused in
//! the same words.
//!
//! NOT HERE YET (said in the package's README): a live query for another
//! app's plugin; the `Mutation` and `Subscription` roots of the schema
//! (intents are methods a view calls); compiled reads of the node.

pub use psi_client_api as api;

pub mod coin;
pub mod picture;
pub mod query;
pub mod wallet;

use api::ApiHandler;
use picture::{Change, Part};
use psibase_client_plugin::{self as pcp, envelope, host, kind, live::Live, Error, Remote, Result};
use tokens_client_api as tokens;

struct Psi;

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new(api::NOT_YOURS));
    }
    Ok(())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    picture::user_is(&user);
    Ok(user)
}

fn wallet_plugin() -> tokens::api::Proxy<Remote> {
    tokens::api::Proxy(Remote::new(api::WALLET))
}

/// What `user` holds at psi: the address in the token service, as the
/// wallet's plugin takes one.
fn held_at_psi(user: &str) -> tokens::Address {
    tokens::Address {
        trustee: api::SERVICE.into(),
        beneficiary: user.into(),
        kind: api::HELD_KIND,
        tag: 0,
        ..tokens::Address::default()
    }
}

/// What psi runs by: from what is held; read once where it is not.
async fn started() -> Result<picture::Config> {
    picture::ensure(&[Part::Head].into_iter().collect()).await?;
    picture::config().ok_or_else(|| Error::new(api::NOT_STARTED))
}

/// The seconds since 1970 by the device's clock: only for where an
/// unconfirmed payment is shown until the chain says where it went.
fn now() -> u32 {
    (pcp::now_ms() / 1000) as u32
}

/// One action of the service, as one transaction. Its id. `change` shows
/// at once as not yet confirmed; then as the chain says.
async fn act(method: &str, data: Vec<u8>, change: Change) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(method, data);
    let change = picture::begin(change);
    match transaction.submit().await {
        Ok(applied) => {
            picture::confirm(change, applied.block.clone());
            Ok(applied.id)
        }
        Err(error) => {
            picture::drop_change(change);
            Err(error)
        }
    }
}

/// ONE transaction this plugin opened: the person's own transfer of
/// `amount` of `token` from `from` to `to`, asked of the wallet's plugin
/// into it (the person approves it in the wallet's own view, where no
/// permission of theirs covers it), and after it the service's action
/// `then`, where there is one. A transfer the person declines, or the
/// wallet refuses, ends it: nothing was sent, and nothing of it is. Where
/// THE WALLET NEEDS THE PERSON first (its `needs-user`, naming its
/// request), the failure is passed on as the wallet said it: only so can a
/// host take the person to the wallet's own view of that request.
async fn through_wallet(
    token: u32,
    amount: u64,
    from: tokens::Address,
    to: tokens::Address,
    memo: &str,
    then: Option<(&str, Vec<u8>)>,
    change: Change,
) -> Result<String> {
    // (The wallet's plugin takes an amount as the token writes it: it says how.)
    let written = wallet_plugin().to_decimal(token, amount).await?;
    let tx = host::open_transaction().await?;
    match wallet_plugin()
        .request_payment(
            tx.handle(),
            token,
            written,
            from,
            to,
            memo.to_string(),
            None,
            "/".to_string(),
        )
        .await
    {
        Ok(true) => {}
        Ok(false) => {
            tx.drop().await?;
            return Err(Error::of(kind::DECLINED, "declined"));
        }
        Err(error) => {
            tx.drop().await?;
            return Err(error);
        }
    }
    if let Some((method, data)) = then {
        if let Err(error) = tx.add(method, data).await {
            tx.drop().await?;
            return Err(error);
        }
    }
    let change = picture::begin(change);
    match tx.submit().await {
        Ok(applied) => {
            picture::confirm(change, applied.block.clone());
            Ok(applied.id)
        }
        Err(error) => {
            picture::drop_change(change);
            Err(error)
        }
    }
}

/// Whether what psi pays `user` would land in their own balance now, as
/// psi's query says it (`lands`: the token service's rule for a deposit by
/// another account, as the person set it in their wallet). It is not
/// psi's state and no event of psi says it changed: it is asked here,
/// when a payment is about to be made, and is not kept.
async fn lands(user: &str) -> Result<bool> {
    let asked = format!(r#"query {{ lands(account: "{user}") }}"#);
    // (As the picture reads: the stamped read, or the plain query of a client without it.)
    let body = match host::read(asked.clone()).await {
        Ok(read) => read.body,
        Err(_) => host::query(asked).await?.into_bytes(),
    };
    let answer: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| Error::new(format!("psi's answer: {e}")))?;
    answer["data"]["lands"].as_bool().ok_or_else(|| {
        Error::new(format!(
            "psi refused the query: {}",
            answer.get("errors").cloned().unwrap_or_default()
        ))
    })
}

/// ONE transaction this plugin opened: the service's action `method`,
/// which pays the person `amount` of `token`, AND THE PERSON'S OWN
/// TRANSFER OF IT HOME where psi's payment would not land in their
/// balance by itself (the service then holds it for them at psi): that
/// transfer is asked of the wallet's plugin into the same transaction.
/// THE WALLET ASKS THE PERSON, in its own view, before anything is sent.
/// Yes: its transfer follows the service's action, and the psi is in their
/// balance when the transaction is applied. No: the service's action is
/// sent alone, and what it pays stays held at psi. (The owner, 2026-12-20:
/// "psi -> wallet plugin -> acceptFromPsi? Yes | No; psi -> user:user or
/// psi -> psi:user. All one transaction, but confirmation before
/// withdraw".)
///
/// A wallet set to let psi in is not asked: the service pays its balance
/// directly. `amount` unknown (the payment is not among what is held of
/// the person's own) or nothing: the service's action alone. Where THE
/// WALLET NEEDS THE PERSON first (its `needs-user`, naming its request),
/// the failure is passed on as the wallet said it, and nothing is sent.
async fn paid_home(
    user: &str,
    token: u32,
    amount: Option<u64>,
    method: &str,
    data: Vec<u8>,
    change: Change,
) -> Result<String> {
    let amount = match amount {
        Some(amount) if amount > 0 && !lands(user).await? => amount,
        _ => return act(method, data, change).await,
    };
    let written = wallet_plugin().to_decimal(token, amount).await?;
    let tx = host::open_transaction().await?;
    if let Err(error) = tx.add(method, data).await {
        tx.drop().await?;
        return Err(error);
    }
    // (Yes: the wallet's transfer is in the transaction now. No: it is not.)
    if let Err(error) = wallet_plugin()
        .request_payment(
            tx.handle(),
            token,
            written,
            held_at_psi(user),
            tokens::Address::own(user.to_string()),
            "from psi".to_string(),
            None,
            "/".to_string(),
        )
        .await
    {
        tx.drop().await?;
        return Err(error);
    }
    let change = picture::begin(change);
    match tx.submit().await {
        Ok(applied) => {
            picture::confirm(change, applied.block.clone());
            Ok(applied.id)
        }
        Err(error) => {
            picture::drop_change(change);
            Err(error)
        }
    }
}

/// The person's own payments as held, read where they are not.
async fn mine() -> Result<picture::Mine> {
    picture::ensure(&[Part::Mine].into_iter().collect()).await?;
    picture::mine().map_err(Error::new)
}

impl ApiHandler for Psi {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        picture::user_is(&user);
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        pcp::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn bid(&self, term: u8, amount: u64) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if !psi_core::is_term(term) {
            return Err(Error::new(api::NO_TERM));
        }
        if amount == 0 {
            return Err(Error::new(api::NO_AMOUNT));
        }
        let config = started().await?;
        let change = Change::Bid {
            closing: config.calendar().closing_at(now()),
            term,
            amount,
        };
        // The service's `bid(term, amount)`.
        through_wallet(
            config.token,
            amount,
            tokens::Address::default(),
            held_at_psi(&user),
            "bond pool",
            Some(("bid", psio::to_pssz(&(term, amount)))),
            change,
        )
        .await
    }

    async fn claim(&self, closing: u32, term: u8) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        // The service's `claim(closing, term)`.
        act(
            "claim",
            psio::to_pssz(&(closing, term)),
            Change::BidGone { closing, term },
        )
        .await
    }

    async fn redeem(&self, closing: u32, term: u8) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let token = started().await?.token;
        // What it pays: the person's share of the pool's bonds, one psi a bond.
        let bonds = mine()
            .await?
            .bids
            .get(&(closing, term))
            .map(|bid| psi_core::share(bid.paid, bid.pool_paid, bid.pool_bonds));
        // The service's `redeem(closing, term)`.
        paid_home(
            &user,
            token,
            bonds,
            "redeem",
            psio::to_pssz(&(closing, term)),
            Change::BidGone { closing, term },
        )
        .await
    }

    async fn redeem_bonds(&self, maturity: u32, amount: u64) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if amount == 0 {
            return Err(Error::new(api::NO_AMOUNT));
        }
        let token = started().await?.token;
        // The service's `redeemBonds(maturity, amount)`: one psi a bond.
        paid_home(
            &user,
            token,
            Some(amount),
            "redeemBonds",
            psio::to_pssz(&(maturity, amount)),
            Change::Other,
        )
        .await
    }

    async fn bid_btc(&self, amount: u64) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if amount == 0 {
            return Err(Error::new(api::NO_AMOUNT));
        }
        let config = started().await?;
        if config.btc == 0 {
            return Err(Error::new(api::NO_BTC));
        }
        let change = Change::BtcBid {
            day: config.calendar().day_at(now()),
            amount,
        };
        // The service's `bidBtc(amount)`.
        through_wallet(
            config.btc,
            amount,
            tokens::Address::default(),
            held_at_psi(&user),
            "btc pool",
            Some(("bidBtc", psio::to_pssz(&(amount,)))),
            change,
        )
        .await
    }

    async fn claim_day(&self, day: u32) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let token = started().await?.token;
        // What it pays: the person's share of the psi the day sold.
        let psi = mine()
            .await?
            .btc_bids
            .get(&day)
            .map(|bid| psi_core::share(bid.paid, bid.day_btc, bid.day_psi));
        // The service's `claimDay(day)`.
        paid_home(
            &user,
            token,
            psi,
            "claimDay",
            psio::to_pssz(&(day,)),
            Change::BtcBidGone { day },
        )
        .await
    }

    async fn pay_line(&self, id: u8) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        // The service's `payLine(id)`.
        act("payLine", psio::to_pssz(&(id,)), Change::Other).await
    }

    async fn take_out(&self, token: u32, amount: u64) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if amount == 0 {
            return Err(Error::new(api::NO_AMOUNT));
        }
        through_wallet(
            token,
            amount,
            held_at_psi(&user),
            tokens::Address::own(user),
            "from psi",
            None,
            Change::Other,
        )
        .await
    }

    async fn accept(&self) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let token = started().await?.token;
        // THE WALLET'S TO ASK AND TO ADD: the person's own `tokens.accept`,
        // into a transaction this plugin opened and submits. Where the
        // wallet needs the person first, its failure is passed on as it is.
        let tx = host::open_transaction().await?;
        match wallet_plugin()
            .accept_into(tx.handle(), token, "/".to_string())
            .await
        {
            Ok(said) if said == tokens::accepting::ADDED => {
                let change = picture::begin(Change::Other);
                match tx.submit().await {
                    Ok(applied) => {
                        picture::accepted_by(&user);
                        picture::confirm(change, applied.block.clone());
                        Ok(applied.id)
                    }
                    Err(error) => {
                        picture::drop_change(change);
                        Err(error)
                    }
                }
            }
            Ok(said) if said == tokens::accepting::HELD => {
                tx.drop().await?;
                picture::accepted_by(&user);
                Ok(String::new())
            }
            Ok(_) => {
                tx.drop().await?;
                Err(Error::of(kind::DECLINED, "declined"))
            }
            Err(error) => {
                tx.drop().await?;
                Err(error)
            }
        }
    }

    async fn coin(
        &self,
        _token: u32,
        name: String,
        side: u8,
        detail: u8,
    ) -> Result<pcp::coin::Coin> {
        // To anybody, with no question, and of the arguments alone: no
        // account is looked at and nothing is read (the form's rules).
        pcp::coin::answer(side, detail, |side, detail| {
            coin::drawn(&name, side, detail)
        })
    }

    async fn account_kinds(&self) -> Result<Vec<pcp::account_kinds::AccountKind>> {
        pcp::account_kinds::answer([(psi_core::HELD, api::HELD_NAME)])
    }
}

/// One answer of a live query: the query run over what is held, after
/// the parts it selects and that are not held were read. A query that was
/// just opened while the service's events are not followed reads all it
/// selects.
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    picture::user_is(&user);
    let opened = reader.just_opened();
    // (Each round reads what the round before noted; a query selects a
    // fixed set of parts, so the second round has all of it. The bound is
    // for a part that goes stale while another is read.)
    for round in 0..4 {
        let root = query::Root::new(user.clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let reads = root.reads.take();
        if round == 0 && opened && !picture::following() {
            picture::stale(&reads);
        }
        if !picture::to_read(&reads).is_empty() {
            // (What was read is also another open query's to say.)
            if picture::ensure(&reads).await? {
                picture::announce();
            }
            continue;
        }
        let wallet = root.wallet.get();
        if wallet {
            picture::watch_wallet();
        }
        let issued = root.issued.get();
        if issued {
            picture::watch_issued();
        }
        let block = picture::as_of(&reads);
        reader.selected(reads);
        return Ok(Live {
            block,
            pending: root.pending.get(),
            followed: picture::followed()
                && (!wallet || picture::wallet_followed())
                && (!issued || picture::issued_followed()),
            answer,
        });
    }
    Err(Error::new("what the query selects could not be read"))
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Psi, &m.method, &m.body).await
    },
}
