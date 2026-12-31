//! A client plugin that does nothing useful, for psicl's tests. Built for
//! `wasm32-unknown-unknown` it imports only `psi.send`, `psi.log` and
//! `psi.now_ms`: the four-function interface with nothing else.

use pcp::{
    host, interface, table, AccountNumber, MethodNumber, Notify, Remote, Result, Signal, Table,
};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Who {
    pub user: String,
    pub service: String,
    pub chain: String,
    pub sender: String,
    pub origin: String,
}

/// Kept by the host, on this device: how often `count` was called.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Counter {
    pub name: String,
    pub count: u64,
}
table!(Counter, persistent, String, |row| row.name.clone());

interface! {
    pub trait Api = "echo" {
        /// The text back.
        fn echo(text: String) -> String;
        /// Who is signed in, what this plugin is called here, and who asks.
        fn who() -> Who;
        /// Asks the client plugin of the service `to` who is asking it.
        fn relay(to: String) -> Who;
        /// One more than the last time, across starts of the program.
        fn count(name: String) -> u64;
        fn fail(why: String);
        /// One transaction of one action of this plugin's own service.
        fn act(method: String, data: Vec<u8>) -> String;
        /// One transaction across two apps: this plugin opens it and adds
        /// `method`, the plugin of `with` joins and adds `their_method`,
        /// this plugin submits.
        fn act_with(with: String, method: String, their_method: String) -> String;
        /// Adds `method` of this plugin's own service to the transaction
        /// of the plugin that asks.
        fn join(method: String);
        /// Opens a transaction and asks the plugin of `with` to submit it,
        /// which is not its to do: the refusal, in words.
        fn tempt(with: String) -> String;
        /// Tries to submit the transaction of the plugin that asks, which
        /// it did not open: what the host said.
        fn grab() -> String;
        /// Asks the user, and says what was chosen.
        fn ask(title: String, choices: Vec<String>) -> String;

        // ---- as a shop: another app that takes payments through the wallet ----
        /// Asks the user (through the wallet's plugin, which has the client
        /// ask) for a standing permission. Whether it was given.
        fn shop_ask(token: u32, each: String, total: String, days: u32) -> bool;
        /// What the wallet says this app may take: "each / total / left".
        fn shop_permission(token: u32) -> Option<String>;
        /// Takes a payment under the standing permission. The transaction.
        fn shop_charge(token: u32, amount: String, memo: String) -> String;
        fn shop_give_up(token: u32);
        /// The user's balances, as the wallet lets this app see them.
        fn shop_balances() -> Vec<String>;
        /// As an app that sells: ONE transaction of two apps' actions.
        /// This plugin opens it, asks the WALLET's plugin to add the
        /// payment of `amount` of `token` from the user to `to` (an
        /// account: its balance; or `trustee.beneficiary.type`: what the
        /// trustee holds for the beneficiary) if the user lets it
        /// (`request_payment`: the wallet builds its own action, this
        /// plugin never does), adds `method` of its OWN service with
        /// `data`, and submits. `standing`: it also asks to do the like in
        /// future without asking (2 a payment, 5 in any 30 days). `back`:
        /// where a page would have the user return (a terminal view gives
        /// none). "paid <transaction>", or "declined": nothing was sent.
        fn shop_buy(token: u32, amount: String, to: String, memo: String, method: String, data: Vec<u8>, standing: bool, back: String) -> String;
        /// Emits `echoed(text, times)` to this app's views.
        fn shout(text: String, times: u32);
        /// Tries to reach the vault, which no module may: what came back.
        fn poke_vault() -> String;
        /// One transaction of this app's service's action `method` with up
        /// to three text arguments, carrying one piece of evidence (none
        /// if `verify` is empty): the claim (hex) that `verify` checks
        /// against `proof`. The transaction's id.
        fn prove(method: String, arguments: Vec<String>, verify: String, claim: String, proof: String) -> String;
        /// Attaches one piece of evidence (and no action) to the
        /// transaction of the plugin that asks
        /// (`SharedTransaction::evidence`): whether the host took it, and
        /// the host's words if it did not.
        fn attach(verify: String, claim: String, proof: String) -> (bool, String);
        /// One transaction of this app's service's action `method` (no
        /// arguments) with one piece of evidence that is ATTACHED: by the
        /// plugin of `with` (this same test plugin under another account),
        /// or by this plugin itself when `with` is empty. With
        /// `their_method`, the plugin of `with` also adds that action of
        /// its own service. Whether it was applied, and the transaction's
        /// id or the words of the failure (the attaching's, if that failed).
        fn prove_with(with: String, method: String, their_method: String, verify: String, claim: String, proof: String) -> (bool, String);
        /// Asks the host for a service it does not have, as a plugin built
        /// for a newer host would: whether the failure is recognised as
        /// "no such method" (`Error::is_unknown_method`), which is what a
        /// plugin falls back on, and its words.
        fn ask_newer_host() -> (bool, String);
        /// Asks ANOTHER app's plugin (`to`) for a list of its own
        /// (`method`, whose one argument is a page), as an app that has
        /// no business reading it would: whether it was answered, and the
        /// other plugin's words if it was not.
        fn peek(to: String, method: String) -> (bool, String);
        /// Asks the contacts app's plugin (`to`) for one contact
        /// (`pick`), or for the account a name stands for (`resolve`, when
        /// `text` is not empty), as an app does: whether it was answered,
        /// and the account (or the other plugin's words if it was not).
        fn contact_from(to: String, text: String) -> (bool, String);
        /// One request to a host outside the network (`host::outside`),
        /// from wherever this was called: whether the host made it, and
        /// then `<status> <content type> <the body as text>`; otherwise
        /// the host's words.
        fn outside(host: String, method: String, path: String, content_type: String, body: String) -> (bool, String);
        /// Has ANOTHER app's plugin (`to`, this same test plugin under
        /// another account) make the request: a plugin of one app asking
        /// on a chain of requests another app's page started.
        fn outside_through(to: String, host: String, path: String) -> (bool, String);

        // ---- as an app that SENDS IN THE BACKGROUND
        // (packages/user/Supervisor/BACKGROUND-SEND.md) ----
        /// Whether the host says the person's switch is on for this app
        /// (`host::background`): nobody is asked.
        fn bg_on() -> bool;
        /// Has the person asked (`host::background_ask`), with this app's
        /// own words for why. Whether they allowed it, and the host's words
        /// if it would not ask.
        fn bg_ask(reason: String) -> (bool, String);
        /// ONE SEND OF THE PLUGIN'S OWN ACCORD. Answers at once, with the
        /// number of this send (1 for the first since the plugin started),
        /// having started a task of its own that asks for one wake, for
        /// now (`host::wake_at`). WHEN THE WAKE COMES that task, serving
        /// nobody, sends this app's service's action `method` under `words`
        /// (`submit_under`), and keeps what became of it for `bg_sent`.
        fn bg_arm(method: String, data: Vec<u8>, words: String) -> u32;
        /// What became of send `number`: whether it was applied, and then
        /// the transaction's id; otherwise the refusal, in the host's
        /// words. Answered when it is known (it waits for the thing
        /// itself, on no clock).
        fn bg_sent(number: u32) -> (bool, String);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "echo.events" {
            fn echoed(text: String, times: u32);
        }
    }
}

struct Echo;

thread_local! {
    /// What became of each transaction this plugin sent of its own accord
    /// (`bg_arm`), by its number less one: none while it is not known.
    static BG_SENT: RefCell<Vec<Option<(bool, String)>>> = const { RefCell::new(Vec::new()) };
    static BG_SENT_MORE: Signal = Signal::new();
}

/// The number of the method a test names in text. A plugin holds its
/// methods as numbers (`method!`); this one is told them, so it turns the
/// text here, once, before anything is sent. Text that names no method is
/// this plugin's own failure, in words: no host is asked.
fn method(name: &str) -> Result<MethodNumber> {
    match name.parse::<MethodNumber>() {
        Ok(number) if number.value != 0 => Ok(number),
        _ => Err(pcp::Error::new(format!("{name:?} is no method's name"))),
    }
}

/// The number of the verify service a test names in text, as [`method`]
/// is for a method. None: the text names no account.
fn verifier(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_text(name)
}

/// What a test is told of a text that names no account.
fn no_account(name: &str) -> String {
    format!("{name:?} is no account's name")
}

/// A transaction's id as a test reads it: the 32 bytes the host gave, in
/// small hex letters. Empty where the host gave none.
fn id_text(applied: &host::Applied) -> String {
    applied
        .id
        .map(|id| id.iter().map(|byte| format!("{byte:02x}")).collect())
        .unwrap_or_default()
}

/// Attaches one piece of evidence to `tx`: whether the host took it, and
/// the host's words if it did not.
async fn attach_to(
    tx: &host::SharedTransaction,
    verify: String,
    claim: String,
    proof: String,
) -> Result<(bool, String)> {
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let claim = claim
        .as_bytes()
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(*pair.get(1)?)?))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| pcp::Error::new("the claim is hex"))?;
    let Some(verify) = verifier(&verify) else {
        return Ok((false, no_account(&verify)));
    };
    match tx.evidence(verify, claim, proof.into_bytes()).await {
        Ok(()) => Ok((true, String::new())),
        Err(error) => Ok((false, error.message().to_string())),
    }
}

fn wallet() -> tokens_client_api::api::Proxy<Remote> {
    tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE))
}

impl ApiHandler for Echo {
    async fn echo(&self, text: String) -> Result<String> {
        events::api::Proxy(Notify::views()).echoed(text.clone(), 1);
        Ok(text)
    }
    async fn who(&self) -> Result<Who> {
        Ok(Who {
            user: host::user(),
            service: host::service(),
            chain: host::chain(),
            sender: host::sender(),
            origin: host::origin(),
        })
    }
    async fn relay(&self, to: String) -> Result<Who> {
        api::Proxy(Remote::to(to)).who().await
    }
    async fn count(&self, name: String) -> Result<u64> {
        let table = Table::<Counter>::new();
        loop {
            let old = table.get(&name).await?;
            let new = Counter {
                name: name.clone(),
                count: old.as_ref().map_or(0, |c| c.count) + 1,
            };
            // Another call may have counted while this one waited for the host.
            if table.put_if(&new, old.as_ref()).await? {
                return Ok(new.count);
            }
        }
    }
    async fn fail(&self, why: String) -> Result<()> {
        Err(why.into())
    }
    async fn act(&self, method: String, data: Vec<u8>) -> Result<String> {
        let mut tx = host::transaction();
        tx.add(self::method(&method)?, data);
        Ok(id_text(&tx.submit().await?))
    }
    async fn act_with(&self, with: String, method: String, their_method: String) -> Result<String> {
        let method = self::method(&method)?;
        let tx = host::open_transaction().await?;
        tx.add(method, vec![]).await?;
        api::Proxy(Remote::to(with)).join(their_method).await?;
        Ok(id_text(&tx.submit().await?))
    }
    async fn join(&self, method: String) -> Result<()> {
        let method = self::method(&method)?;
        host::join_callers_transaction()
            .await?
            .add(method, vec![])
            .await
    }
    async fn tempt(&self, with: String) -> Result<String> {
        // Open while the other plugin is asked: it is asked into this one.
        let _tx = host::open_transaction().await?;
        api::Proxy(Remote::to(with)).grab().await
    }
    async fn grab(&self) -> Result<String> {
        match host::join_callers_transaction().await?.submit().await {
            Ok(applied) => Ok(format!("submitted {}", id_text(&applied))),
            Err(error) => Ok(error.message().to_string()),
        }
    }
    async fn shop_ask(&self, token: u32, each: String, total: String, days: u32) -> Result<bool> {
        wallet().request_permission(token, each, total, days).await
    }
    async fn shop_permission(&self, token: u32) -> Result<Option<String>> {
        Ok(wallet()
            .my_permission(token)
            .await?
            .map(|p| format!("{} / {} / {}", p.each, p.total, p.left)))
    }
    async fn shop_charge(&self, token: u32, amount: String, memo: String) -> Result<String> {
        Ok(wallet()
            .pay(token, amount, memo, host::user())
            .await?
            .transaction)
    }
    async fn shop_give_up(&self, token: u32) -> Result<()> {
        wallet().give_up(token).await
    }
    async fn shop_balances(&self) -> Result<Vec<String>> {
        // The read grant is asked for first (the user decides in the
        // wallet's own view); the read itself asks nobody.
        if wallet().request_read().await? != tokens_client_api::read::GRANTED {
            return Err(pcp::Error::of(
                pcp::kind::DECLINED,
                "you did not let shop see your balances",
            ));
        }
        let page = wallet().balances_of_user(pcp::Page::first(20)).await?;
        Ok(page
            .nodes()
            .map(|b| format!("{} {}", b.balance, b.label))
            .collect())
    }
    async fn shop_buy(
        &self,
        token: u32,
        amount: String,
        to: String,
        memo: String,
        method: String,
        data: Vec<u8>,
        standing: bool,
        back: String,
    ) -> Result<String> {
        use tokens_client_api::{Address, Limits};
        let to = match to.split('.').collect::<Vec<_>>().as_slice() {
            [account] => Address::own(*account),
            [trustee, beneficiary, kind] => Address::held(
                *trustee,
                *beneficiary,
                kind.parse()
                    .map_err(|_| pcp::Error::new("a type is a number"))?,
            ),
            _ => {
                return Err(pcp::Error::new(
                    "to: an account, or trustee.beneficiary.type",
                ))
            }
        };
        let standing = standing.then(|| Limits {
            each: "2".to_string(),
            total: "5".to_string(),
            days: 30,
        });
        let method = self::method(&method)?;
        let tx = host::open_transaction().await?;
        // The wallet's answer: it added its action (true), the user said no
        // (false), or the user has to decide first (`needs-user`: where a
        // view can be shown the client holds this call meanwhile and the
        // answer that comes is the one after the decision).
        match wallet()
            .request_payment(token, amount, Address::default(), to, memo, standing, back)
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                tx.drop().await?;
                return Ok("declined".to_string());
            }
            Err(error) => {
                let _ = tx.drop().await;
                return Err(error);
            }
        }
        tx.add(method, data).await?;
        Ok(format!("paid {}", id_text(&tx.submit().await?)))
    }
    async fn poke_vault(&self) -> Result<String> {
        match Remote::to("vault").call_raw("sign", vec![0; 32]).await {
            Ok(bytes) => Ok(format!("the vault answered {} bytes", bytes.len())),
            Err(error) => Ok(error.message().to_string()),
        }
    }
    async fn prove(
        &self,
        method: String,
        arguments: Vec<String>,
        verify: String,
        claim: String,
        proof: String,
    ) -> Result<String> {
        let data = match arguments.as_slice() {
            [] => psio::to_pssz(&()),
            [a] => psio::to_pssz(&(a.clone(),)),
            [a, b] => psio::to_pssz(&(a.clone(), b.clone())),
            [a, b, c] => psio::to_pssz(&(a.clone(), b.clone(), c.clone())),
            _ => return Err("at most three arguments".to_string().into()),
        };
        let mut tx = host::transaction();
        tx.add(self::method(&method)?, data);
        if !verify.is_empty() {
            let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
            let claim = claim
                .as_bytes()
                .chunks(2)
                .map(|pair| Some(digit(pair[0])? << 4 | digit(*pair.get(1)?)?))
                .collect::<Option<Vec<u8>>>()
                .ok_or_else(|| pcp::Error::new("the claim is hex"))?;
            let verify = verifier(&verify).ok_or_else(|| pcp::Error::new(no_account(&verify)))?;
            tx.evidence(verify, claim, proof.into_bytes());
        }
        Ok(id_text(&tx.submit().await?))
    }
    async fn attach(&self, verify: String, claim: String, proof: String) -> Result<(bool, String)> {
        attach_to(
            &host::join_callers_transaction().await?,
            verify,
            claim,
            proof,
        )
        .await
    }
    async fn prove_with(
        &self,
        with: String,
        method: String,
        their_method: String,
        verify: String,
        claim: String,
        proof: String,
    ) -> Result<(bool, String)> {
        let method = self::method(&method)?;
        let tx = host::open_transaction().await?;
        tx.add(method, psio::to_pssz(&())).await?;
        let attached = match with.is_empty() {
            true => attach_to(&tx, verify, claim, proof).await?,
            false => {
                api::Proxy(Remote::to(&with))
                    .attach(verify, claim, proof)
                    .await?
            }
        };
        if !attached.0 {
            tx.drop().await?;
            return Ok((false, format!("not attached: {}", attached.1)));
        }
        if !their_method.is_empty() {
            api::Proxy(Remote::to(&with)).join(their_method).await?;
        }
        match tx.submit().await {
            Ok(applied) => Ok((true, id_text(&applied))),
            Err(error) => Ok((false, error.message().to_string())),
        }
    }
    async fn ask_newer_host(&self) -> Result<(bool, String)> {
        match Remote::to("host")
            .call_raw("a_service_of_a_newer_host", Vec::new())
            .await
        {
            Ok(_) => Ok((false, "the host answered".to_string())),
            Err(error) => Ok((error.is_unknown_method(), error.message().to_string())),
        }
    }
    async fn peek(&self, to: String, method: String) -> Result<(bool, String)> {
        match Remote::to(&to)
            .call_raw(&method, psio::to_pssz(&(pcp::Page::first(10),)))
            .await
        {
            Ok(bytes) => Ok((true, format!("answered {} bytes", bytes.len()))),
            Err(error) => Ok((false, error.message().to_string())),
        }
    }
    async fn contact_from(&self, to: String, text: String) -> Result<(bool, String)> {
        let asked = match text.is_empty() {
            true => Remote::to(&to)
                .call_raw("pick", psio::to_pssz(&()))
                .await
                .and_then(|bytes| Ok(psio::from_pssz::<String>(&bytes)?)),
            false => Remote::to(&to)
                .call_raw("resolve", psio::to_pssz(&(text,)))
                .await
                .and_then(|bytes| {
                    Ok(psio::from_pssz::<Option<String>>(&bytes)?
                        .unwrap_or_else(|| "(nobody)".to_string()))
                }),
        };
        match asked {
            Ok(account) => Ok((true, account)),
            Err(error) => Ok((false, error.message().to_string())),
        }
    }
    async fn shout(&self, text: String, times: u32) -> Result<()> {
        events::api::Proxy(Notify::views()).echoed(text, times);
        Ok(())
    }
    async fn outside(
        &self,
        host: String,
        method: String,
        path: String,
        content_type: String,
        body: String,
    ) -> Result<(bool, String)> {
        match host::outside(
            host,
            host::OutsideRequest {
                method,
                path,
                content_type,
                body: body.into_bytes(),
            },
        )
        .await
        {
            Ok(answer) => Ok((
                true,
                format!(
                    "{} {} {}",
                    answer.status,
                    answer.content_type,
                    String::from_utf8_lossy(&answer.body)
                ),
            )),
            Err(error) => Ok((false, error.message().to_string())),
        }
    }
    async fn outside_through(
        &self,
        to: String,
        host: String,
        path: String,
    ) -> Result<(bool, String)> {
        api::Proxy(Remote::to(&to))
            .outside(host, "GET".to_string(), path, String::new(), String::new())
            .await
    }
    async fn ask(&self, title: String, choices: Vec<String>) -> Result<String> {
        let index = host::ask(host::Question {
            title,
            text: String::new(),
            choices: choices.clone(),
        })
        .await?;
        Ok(choices.get(index as usize).cloned().unwrap_or_default())
    }
    async fn bg_on(&self) -> Result<bool> {
        host::background().await
    }
    async fn bg_ask(&self, reason: String) -> Result<(bool, String)> {
        match host::background_ask(reason).await {
            Ok(allowed) => Ok((allowed, String::new())),
            Err(error) => Ok((false, error.to_string())),
        }
    }
    async fn bg_arm(&self, method: String, data: Vec<u8>, words: String) -> Result<u32> {
        // (The name is turned before the send is numbered or its task
        // started: text that names no method arms nothing.)
        let method = self::method(&method)?;
        let number = BG_SENT.with(|sent| {
            let mut sent = sent.borrow_mut();
            sent.push(None);
            sent.len()
        });
        // A task of the plugin's own: it serves no request when the wake
        // comes, so what it sends then is sent of the plugin's own accord.
        pcp::spawn(async move {
            let became = match host::wake_at(pcp::now_ms() / 1000).await {
                Err(error) => (false, error.to_string()),
                Ok(()) => {
                    let mut tx = host::transaction();
                    tx.add(method, data);
                    match tx.submit_under(words).await {
                        Ok(applied) => (true, id_text(&applied)),
                        Err(error) => (false, error.to_string()),
                    }
                }
            };
            BG_SENT.with(|sent| sent.borrow_mut()[number - 1] = Some(became));
            BG_SENT_MORE.with(|more| more.notify_all());
            Ok(())
        });
        Ok(number as u32)
    }
    async fn bg_sent(&self, number: u32) -> Result<(bool, String)> {
        let more = BG_SENT_MORE.with(|more| more.clone());
        loop {
            // (Taken before the look: what comes between the look and the
            // wait is not missed.)
            let next = more.wait();
            let known = BG_SENT.with(|sent| {
                sent.borrow()
                    .get((number as usize).wrapping_sub(1))
                    .cloned()
            });
            match known {
                None => return Err(pcp::Error::new(format!("there is no send {number}"))),
                Some(Some(became)) => return Ok(became),
                Some(None) => next.await,
            }
        }
    }
}

pcp::export! {
    interfaces: [api::Tag, events::api::Tag],
    tables: [Counter],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Echo, &m.method, &m.body).await },
}
