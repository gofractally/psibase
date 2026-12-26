//! The Ethereum bridge's client plugin: `eth`'s `/client/client-plugin.wasm`.
//!
//! WHAT A VIEW SHOWS it reads through live queries (`live.rs`): the
//! plugin reads the bridge's query service once, keeps what it read, and
//! from then on applies what the service says (`ethbridge::ui::BridgeUi`)
//! with no read. What the user did here and the chain has not said yet
//! shows at once, as pending.
//!
//! WHAT THE USER DOES is an intent of this interface: one transaction of
//! the bridge's own action (and, for a withdrawal that needs it, the
//! wallet's action that puts what is missing into what the bridge holds
//! for the user, which the wallet's plugin adds). Each answers the
//! transaction's id.
//!
//! A proof of what happened on Ethereum (finality, a deposit, a batch's
//! execution) is published by `prove`: one transaction of the bridge's
//! action WITH ITS EVIDENCE, the claim checked by the relay's validator
//! (`ethrelay+255`). The validator is the relay's, so THE RELAY'S PLUGIN
//! ATTACHES THE EVIDENCE to the transaction this plugin opens and hands
//! it (gofractally/psibase#2954): this plugin adds its own action and
//! submits. The plugin is handed the proof; it has no source of one.
//!
//! FOR THE BRIDGE it sends nothing to Ethereum: see
//! `ethereum_client_api::EthCall`.
//!
//! THE ACCOUNT'S OWN ETHEREUM WALLET is `wallet.rs` (what is held and the
//! intents) and `evm.rs` (Ethereum's encodings). It holds no key either:
//! the keys are in the user's vault, which is asked for a public key and
//! for a signature inside a call the app's page began, and an Ethereum
//! node is reached only through the host's `outside` call.

pub use ethereum_client_api as api;
pub mod evidence;
pub mod evm;
pub mod live;
pub mod logic;
pub mod own;
pub mod queries;
pub mod trie;
pub mod wallet;

use api::{ApiHandler, EthCall};
// (The service's word: `queries.rs` names it as its parent does, so that
// the service's own tests can hold the same file.)
pub(crate) use ethbridge::ui::BridgeUi;
use ethbridge::Wrapper as Service;
use live::{Did, Need, Value};
use psibase::ServiceWrapper;
use psibase_client_plugin::{self as pcp, host, kind, Error, Remote, Result};
use wallet::List;

struct Bridge;

// ---------------------------------------------------------------------------
// WHO IS ASKING
// ---------------------------------------------------------------------------

fn own_view_only() -> Result<()> {
    if live::own_view() {
        Ok(())
    } else {
        Err(Error::new("this is for the Ethereum bridge's own view"))
    }
}

pub(crate) fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

// ---------------------------------------------------------------------------
// THE READS
// ---------------------------------------------------------------------------

/// The text of the query a read is made by. `user` is an account name the
/// host gave: it is checked all the same, so that nothing can end the
/// query's string.
pub fn query_of(need: &Need, user: &str) -> Result<String> {
    let named = || {
        if user.is_empty()
            || !user
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(Error::new("not an account name"));
        }
        Ok(user)
    };
    match need {
        Need::Public => Ok(queries::PUBLIC_QUERY.to_string()),
        Need::Mine => Ok(queries::mine_query(named()?)),
        Need::Held(tokens) => {
            if tokens.len() > queries::MAX_COINS {
                return Err(Error::new("at most 50 coins at a time"));
            }
            Ok(queries::held_query(named()?, tokens))
        }
        Need::Batch(nonce) => Ok(queries::batch_query(*nonce)),
        Need::Credited(ids) => Ok(queries::credited_query(ids)),
    }
}

/// What the query service's answer to a read says.
pub fn value_of(need: &Need, text: &str) -> Result<Value> {
    match need {
        Need::Public => queries::public_of(text).map(Value::Public),
        Need::Mine => queries::mine_of(text).map(Value::Mine),
        Need::Held(tokens) => queries::held_of(text).and_then(|held| {
            if held.len() == tokens.len() {
                Ok(Value::Held(held))
            } else {
                Err("the bridge's answer could not be read".to_string())
            }
        }),
        Need::Batch(_) => queries::batch_of(text).map(Value::Batch),
        Need::Credited(ids) => queries::credited_of(text).and_then(|credited| {
            if credited.len() == ids.len() {
                Ok(Value::Credited(credited))
            } else {
                Err("the bridge's answer could not be read".to_string())
            }
        }),
    }
    .map_err(Error::new)
}

/// Makes one read, for `user`: its value and the block it was read at (0:
/// the node did not say).
pub async fn read(need: &Need, user: &str) -> Result<(Value, u32)> {
    let (text, block) = read_text(query_of(need, user)?).await?;
    Ok((value_of(need, &text)?, block))
}

/// One read of the bridge's query service: its answer's text and the
/// block it was read at (0: the node did not say).
pub(crate) async fn read_text(asked: String) -> Result<(String, u32)> {
    let stamped = match host::read(asked.clone()).await {
        Ok(read) => read,
        // (A client without that service: the plain query, whose answer
        // says no block.)
        Err(e) if e.is_unknown_method() => psibase_client_plugin::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
        Err(e) => return Err(e),
    };
    let text = String::from_utf8(stamped.body)
        .map_err(|_| Error::new("the bridge's answer could not be read"))?;
    Ok((text, stamped.block.map_or(0, |block| block.number)))
}

/// The bridge's terms and ETH's totals: as they are kept for the open
/// queries, or (nothing kept) by one read. None: the bridge is not set up.
async fn eth_now() -> Result<Option<queries::OfEth>> {
    if live::public_kept() {
        return Ok(live::bridge_kept());
    }
    match read(&Need::Public, &host::user()).await?.0 {
        Value::Public(public) => Ok(public.of_eth()),
        _ => Err(Error::new("the bridge's answer could not be read")),
    }
}

/// The bridge's terms, the same way (the wallet's part asks them for the
/// Ethereum network the bridge is bound to).
pub(crate) async fn bridge_now() -> Result<Option<queries::Bridge>> {
    Ok(eth_now().await?.map(|bridge| bridge.terms))
}

/// The bridge's terms and its coins as they are shown: as they are kept
/// for the open queries, or (nothing kept) by one read. None: the bridge
/// is not set up.
pub(crate) async fn coins_now() -> Result<Option<(queries::Bridge, Vec<api::Coin>)>> {
    if live::public_kept() {
        return Ok(live::bridge_kept()
            .map(|bridge| bridge.terms)
            .zip(live::coins_kept()));
    }
    match read(&Need::Public, &host::user()).await?.0 {
        Value::Public(public) => Ok(public
            .bridge
            .clone()
            .map(|terms| (terms, live::coins_of(&public)))),
        _ => Err(Error::new("the bridge's answer could not be read")),
    }
}

/// What the plugin HOLDS of the bridge's terms: an Ethereum call is said
/// from that, and nothing is read for it.
fn bridge_held() -> Result<queries::OfEth> {
    live::bridge_kept().ok_or_else(|| {
        Error::new("nothing is known of the bridge yet: it is shown first, then this is asked")
    })
}

/// What the plugin HOLDS of the bridge's coins, the same way.
fn coins_held() -> Result<Vec<api::Coin>> {
    live::coins_kept().ok_or_else(|| {
        Error::new("nothing is known of the bridge yet: it is shown first, then this is asked")
    })
}

/// The coin of `token` among those the plugin holds.
fn coin_held(token: u32) -> Result<api::Coin> {
    coin_of(coins_held()?, token)
}

pub(crate) fn coin_of(coins: Vec<api::Coin>, token: u32) -> Result<api::Coin> {
    coins
        .into_iter()
        .find(|coin| coin.token == token)
        .ok_or_else(|| {
            Error::new(format!(
                "the bridge has no coin with the token {token} here"
            ))
        })
}

/// What the bridge holds for `user` of the coin `token`: as it is kept
/// for the open queries (the wallet's word, where it is in force), or
/// (nothing kept) by one read.
async fn held_now(user: &str, token: u32) -> Result<u64> {
    if let Some(held) = live::held_kept(token) {
        return Ok(held);
    }
    match read(&Need::Held(vec![token]), user).await?.0 {
        Value::Held(held) if held.len() == 1 => Ok(held[0]),
        _ => Err(Error::new("the bridge's answer could not be read")),
    }
}

// ---------------------------------------------------------------------------
// THE COMMANDS
// ---------------------------------------------------------------------------

/// One transaction of one action of the bridge's service. What it changed
/// reaches the views through their live queries: the service's events say
/// it, or, where no events are sent, it is read again.
async fn send(action: psibase::Action) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let applied = transaction.submit().await?;
    live::own_command();
    Ok(applied.id)
}

/// The same, for something the user did that shows at once: it shows as
/// pending until the service says it, and is taken back if the
/// transaction is refused.
async fn send_shown(action: psibase::Action, did: Did) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let shown = live::begin(did);
    match transaction.submit().await {
        Ok(applied) => {
            live::applied(shown, applied.block.as_ref().map(|block| block.number));
            Ok(applied.id)
        }
        Err(error) => {
            live::refused(shown);
            Err(error)
        }
    }
}

/// PUBLISHES ONE PROOF STEP: one transaction of this service's one action
/// with the evidence that action requires ([`publish_all`], of one step).
async fn publish(proof: logic::Proof) -> Result<host::Applied> {
    publish_all(vec![proof]).await
}

/// PUBLISHES PROOF STEPS TOGETHER: ONE TRANSACTION of this service's
/// actions, one for each step and in their order, each with the evidence
/// it requires, WHICH THE RELAY'S PLUGIN ATTACHES. (How many steps one
/// transaction carries is its caller's to keep within a host's bounds:
/// `own::grouped`.) The evidence is for the relay's validator, and a host takes
/// that account in evidence from the relay's own plugin and from no
/// other: so this plugin opens the transaction, adds its action, hands
/// the transaction to the relay's plugin with the fact and its proof,
/// and submits. Evidence adds no action, so nobody is asked: every action
/// is this app's own, asked for by this app's own view. The claim the
/// relay's plugin attached is held to the one this plugin's action will
/// look for; anything else and the transaction is dropped unsent. A host
/// that carries no evidence, or refuses the relay's, refuses in its own
/// words, and that is this call's failure.
pub(crate) async fn publish_all(proofs: Vec<logic::Proof>) -> Result<host::Applied> {
    let transaction = host::open_transaction().await?;
    let attached: Result<()> = async {
        for proof in proofs {
            transaction.add(proof.method, proof.args).await?;
            // (Nobody is asked a question for evidence, so the call keeps
            // the runtime's own limit: past it the transaction is dropped
            // below.)
            let relay = ethrelay_client_api::api::Proxy(Remote::new(live::RELAY));
            let claim = relay
                .attach(transaction.handle(), proof.fact, proof.proof)
                .await?;
            if claim != proof.claim {
                return Err(Error::new(
                    "the relay's plugin attached a claim that is not this fact's: nothing was published",
                ));
            }
        }
        Ok(())
    }
    .await;
    match attached {
        Ok(()) => transaction.submit().await,
        Err(error) => {
            // (Nothing was sent; the transaction ends with this request
            // in any case.)
            let _ = transaction.drop().await;
            Err(error)
        }
    }
}

impl ApiHandler for Bridge {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account: every open query is answered for who is signed
        // in, and the service's events are followed for them.
        live::all_changed();
        live::start();
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "ETH Bridge".to_string(),
            ..Default::default()
        };
        match eth_now().await? {
            None => card
                .lines
                .push("The bridge is not set up on this network".to_string()),
            Some(bridge) => {
                card.lines.push(format!(
                    "{} in the vault  ·  Ethereum chain {}",
                    api::eth(bridge.reserve),
                    bridge.terms.chain_id
                ));
                card.lines.push(match bridge.terms.batch {
                    None => "No batch is outstanding".to_string(),
                    Some(batch) => format!("Batch {batch} is outstanding"),
                });
                if bridge.terms.paused {
                    card.notice = "The bridge is paused".to_string();
                }
            }
        }
        Ok(card)
    }

    async fn live(&self, query: Vec<u8>) -> Result<psibase_client_plugin::live::Live> {
        live::serve(query).await
    }

    async fn withdraw(&self, token: u32, address: String, amount: u64) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let address = logic::address(&address)?;
        if amount == 0 {
            return Err(Error::new("an amount is more than nothing"));
        }
        let (_, coins) = coins_now()
            .await?
            .filter(|(terms, _)| !terms.paused)
            .ok_or_else(|| Error::new("the bridge is not taking withdrawals now"))?;
        // THE COIN ASKED FOR, by its token, as the bridge says its coins:
        // no other coin's token is put into the action.
        let coin = coin_of(coins, token)?;
        // (The bridge's fee is in ETH, and charged on a withdrawal of ETH
        // only: the service's own rule, said once, where the coins are
        // shown.)
        let fee = coin.withdrawal_fee;
        let locked = amount
            .checked_add(fee)
            .ok_or_else(|| Error::new("that is more than the coin's token can hold"))?;
        // What the bridge already holds for the user of this coin counts:
        // only what is missing is put in. (As it is known now; the service
        // TAKES the amount in the action that records the lock, so a
        // figure that moved in between fails the transaction and loses
        // nothing.)
        let held = held_now(&user, coin.token).await?;
        // (The coin's token, and the address as its 20 bytes: the
        // service's action takes no text.)
        let receiver: [u8; 20] = logic::bytes_of(&address)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| Error::new("an Ethereum address is 0x and 40 hex digits"))?;
        let action = Service::pack().withdraw(coin.token, receiver, amount);
        let did = Did::Withdraw {
            token: coin.token,
            address,
            amount,
            fee,
        };
        if held >= locked {
            return send_shown(action, did).await;
        }
        // One transaction across two apps: the wallet's plugin adds the
        // user's payment into what this app holds for them (its own
        // service's action), then this service's withdraw.
        let transaction = host::open_transaction().await?;
        // (A decision of the user's may be awaited: no limit of this plugin's.)
        let wallet =
            tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE).timeout(0));
        let missing = locked - held;
        // The wallet is ASKED to move what is missing from the user's own
        // balance into what this app holds for them. It decides on the
        // user's permission (or asks them) and adds ITS OWN action; this
        // plugin never builds a transfer. The amount is written with the
        // places of the coin's own token.
        let text = api::coin_text(missing, coin.places);
        let from = tokens_client_api::Address::own(user.clone());
        let to = tokens_client_api::Address {
            trustee: api::SERVICE.to_string(),
            beneficiary: user.clone(),
            kind: ethbridge::HELD.value() as _,
            ..Default::default()
        };
        match wallet
            .request_payment(
                transaction.handle(),
                coin.token,
                text,
                from,
                to,
                match coin.contract.is_empty() {
                    true => "ETH withdrawal".to_string(),
                    false => format!("{} withdrawal", coin.label),
                },
                None,
                String::new(),
            )
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                transaction.drop().await?;
                return Err(Error::of(
                    kind::DECLINED,
                    "You declined it in your wallet. Nothing was asked of the bridge.",
                ));
            }
            // `needs-user` with the request's id, or any other failure of
            // the wallet's: as the wallet said it, kind and all.
            Err(error) => {
                transaction.drop().await?;
                return Err(error);
            }
        }
        transaction
            .add(action.method.to_string(), action.rawData.to_vec())
            .await?;
        // (Shown from here: the wallet has agreed, and the request is sent.)
        let shown = live::begin(did);
        match transaction.submit().await {
            Ok(applied) => {
                live::applied(shown, applied.block.as_ref().map(|block| block.number));
                Ok(applied.id)
            }
            Err(error) => {
                live::refused(shown);
                Err(error)
            }
        }
    }

    async fn cancel(&self, request: u64) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        send_shown(Service::pack().cancel(request), Did::Cancel { request }).await
    }

    async fn make_batch(&self) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        send(Service::pack().makeBatch()).await
    }

    async fn gather(&self, batch: u64, signer: u8) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        if signer > 2 {
            return Err(Error::new("a signer is 0, 1 or 2"));
        }
        send(Service::pack().gather(batch, signer)).await
    }

    async fn prove(&self, steps: String) -> Result<Vec<String>> {
        own_view_only()?;
        signed_in()?;
        // Read whole before anything is sent: a step that cannot be
        // published stops all of them.
        // (A coin's registration is held to be the vault's own: by the
        // vault as the plugin holds it, or, where it holds nothing of the
        // bridge and a step may be a registration, by one read.)
        let bridge = match live::bridge_kept() {
            None if logic::may_register(&steps) => eth_now().await?,
            kept => kept,
        };
        let vault: Option<[u8; 20]> = bridge
            .and_then(|bridge| logic::bytes_of(&bridge.terms.vault))
            .and_then(|bytes| bytes.try_into().ok());
        let proofs = logic::proofs(&steps, vault.as_ref())?;
        let count = proofs.len();
        let mut ids = Vec::with_capacity(count);
        let mut failure = None;
        for (n, proof) in proofs.into_iter().enumerate() {
            // A step waits for the one before it to be applied: a header
            // is relayed onto what the last one made known.
            match publish(proof).await {
                Ok(applied) => ids.push(applied.id),
                Err(error) => {
                    // The same kind of failure, saying where it stopped.
                    let said = |text: String| {
                        if error.kind() == kind::PLUGIN {
                            Error::new(text)
                        } else {
                            Error::of(error.kind(), text)
                        }
                    };
                    failure = Some(match (count, n) {
                        (1, _) => error,
                        (_, 0) => said(format!(
                            "step 1 of {count}: {}; nothing was published",
                            error.text()
                        )),
                        _ => said(format!(
                            "step {} of {count}: {}; the {n} before it were published",
                            n + 1,
                            error.text()
                        )),
                    });
                    break;
                }
            }
        }
        // (What a step changed the service says, and the relay's own app
        // says the relay's; where no events are sent, it is read again.)
        if !ids.is_empty() {
            live::own_command();
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(ids),
        }
    }

    async fn deposit_call(&self, token: u32, amount: u64) -> Result<EthCall> {
        // It names the signed-in account (the deposit's recipient).
        own_view_only()?;
        let user = signed_in()?;
        logic::deposit_call(&bridge_held()?.terms, &coin_held(token)?, &user, amount)
    }

    async fn approve_call(&self, token: u32, amount: u64) -> Result<EthCall> {
        own_view_only()?;
        logic::approve_call(&bridge_held()?.terms, &coin_held(token)?, amount)
    }

    async fn register_call(&self, contract: String) -> Result<EthCall> {
        own_view_only()?;
        logic::register_call(&bridge_held()?.terms, &coins_held()?, &contract)
    }

    async fn batch_call(&self, nonce: u64) -> Result<EthCall> {
        own_view_only()?;
        let bridge = bridge_held()?;
        match live::batch_kept(nonce) {
            (Some(batch), Some(detail)) => {
                logic::batch_call(&bridge.terms, &coins_held()?, &batch, &detail)
            }
            _ => Err(Error::new(format!(
                "nothing is known of batch {nonce} yet: it is shown first, then this is asked"
            ))),
        }
    }

    async fn claim_call(&self, token: u32, recipient: String) -> Result<EthCall> {
        own_view_only()?;
        logic::claim_call(&bridge_held()?.terms, &coin_held(token)?, &recipient)
    }

    // THE ACCOUNT'S OWN ETHEREUM WALLET (`wallet.rs`). Each is for this
    // app's own view: another app that calls is refused before anything
    // is looked at, so none learns an address or has anything signed.

    async fn wallet_open(&self, seed: String, more: u32) -> Result<()> {
        own_view_only()?;
        wallet::open(seed, more).await
    }

    async fn wallet_read(&self) -> Result<()> {
        own_view_only()?;
        wallet::read().await
    }

    async fn wallet_quote(
        &self,
        from: String,
        coin: String,
        to: String,
        amount: Vec<u8>,
    ) -> Result<api::Quote> {
        own_view_only()?;
        wallet::quote(from, coin, to, amount).await
    }

    async fn wallet_send(
        &self,
        from: String,
        coin: String,
        to: String,
        amount: Vec<u8>,
    ) -> Result<String> {
        own_view_only()?;
        wallet::send(from, coin, to, amount).await
    }

    async fn wallet_token(&self, contract: String) -> Result<api::TokenSaid> {
        own_view_only()?;
        wallet::token(contract).await
    }

    async fn wallet_add_token(&self, contract: String) -> Result<()> {
        own_view_only()?;
        wallet::add_token(contract).await
    }

    async fn wallet_remove_token(&self, contract: String) -> Result<()> {
        own_view_only()?;
        wallet::remove_token(contract).await
    }

    async fn wallet_ticket(&self, kind: u8) -> Result<String> {
        own_view_only()?;
        wallet::ticket(kind).await
    }

    async fn servers_pick(&self, address: String) -> Result<()> {
        own_view_only()?;
        wallet::pick(List::Nodes, address).await
    }

    async fn servers_own(&self, address: String) -> Result<()> {
        own_view_only()?;
        wallet::own(List::Nodes, address).await
    }

    async fn servers_next(&self, on: bool) -> Result<()> {
        own_view_only()?;
        wallet::next(List::Nodes, on).await
    }

    // A PERSON BRINGS THEIR OWN DEPOSIT OVER (`own.rs`). Each is for this
    // app's own view, as the wallet's are: another app that calls is
    // refused before anything is looked at, so none has anything signed,
    // sent or published, and none learns what the person follows.

    async fn movein_quote(&self, from: String, token: u32, units: u64) -> Result<api::MoveIn> {
        own_view_only()?;
        own::quote(from, token, units).await
    }

    async fn movein_send(&self, from: String, token: u32, units: u64) -> Result<String> {
        own_view_only()?;
        own::send(from, token, units).await
    }

    async fn deposit_add(&self, hash: String) -> Result<()> {
        own_view_only()?;
        own::add(hash).await
    }

    async fn deposit_read(&self) -> Result<()> {
        own_view_only()?;
        own::read().await
    }

    async fn deposit_bring(&self, hash: String) -> Result<Vec<String>> {
        own_view_only()?;
        own::bring(hash).await
    }

    async fn deposit_forget(&self, hash: String) -> Result<()> {
        own_view_only()?;
        own::forget(hash).await
    }

    async fn beacons_pick(&self, address: String) -> Result<()> {
        own_view_only()?;
        wallet::pick(List::Beacons, address).await
    }

    async fn beacons_own(&self, address: String) -> Result<()> {
        own_view_only()?;
        wallet::own(List::Beacons, address).await
    }

    async fn beacons_next(&self, on: bool) -> Result<()> {
        own_view_only()?;
        wallet::next(List::Beacons, on).await
    }
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag],
    // (The wallet's own, kept on the device: public addresses, the
    // person's choices of nodes, the coins they added, what was sent,
    // and the deposits they bring over themselves. No key.)
    tables: [
        wallet::KeptAddress,
        wallet::KeptShown,
        wallet::KeptServers,
        wallet::KeptBeacons,
        wallet::KeptCoin,
        wallet::KeptSend,
        own::KeptMove,
    ],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bridge, &m.method, &m.body).await
    },
}
