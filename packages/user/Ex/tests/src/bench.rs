//! A test chain with the real token service and `ex`: tokens, funded
//! accounts, every action pushed with its trace kept, the transfers `ex`
//! sent read from that trace, and the AUDIT: after every action the token
//! service's rows must equal `ex`'s own figures (I1 to I6 of `actions.md`).

use crate::math;
use crate::rules::{level_row, paid_row, pool_row, spot};
use crate::tables::*;
use crate::{EnterResult, OrderInput, Pair, PlaceResult, Ratio, TakeResult};
use psibase::services::token_types::{Precision, Quantity};
use psibase::services::tokens::{
    self, Address, Kind, Proxies, Tag, Terms, TokenSettings, TransferFlags,
};
use psibase::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const EX: AccountNumber = crate::Wrapper::SERVICE;
pub const TOKENS: AccountNumber = tokens::Wrapper::SERVICE;

pub fn acct(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

pub fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

pub fn ratio(quote: u64, base: u64) -> Ratio {
    Ratio { quote, base }
}

/// One transfer `ex` sent, as the token service was asked for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub token: u32,
    pub from: Address,
    pub to: Address,
    pub amount: u64,
    pub memo: String,
    /// The transfer's `data`, read back from pjson.
    pub data: Value,
}

pub fn address_text(a: &Address) -> String {
    format!("{}.{}.{}.{}", a.trustee, a.beneficiary, a.kind.0, a.tag.0)
}

pub fn address_of(text: &str) -> Address {
    let parts: Vec<&str> = text.split('.').collect();
    assert_eq!(
        parts.len(),
        4,
        "an address is trustee.beneficiary.kind.tag: {text}"
    );
    Address {
        trustee: acct(parts[0]),
        beneficiary: acct(parts[1]),
        kind: Kind(parts[2].parse().unwrap()),
        tag: Tag(parts[3].parse().unwrap()),
    }
}

/// What an action did: its refusal or its result as JSON, and the
/// transfers `ex` sent, in order.
#[derive(Debug, Clone)]
pub struct Done {
    pub refused: Option<String>,
    pub result: Value,
    pub sent: Vec<Sent>,
    /// The events a stage 1 vector states (0 to 6).
    pub events: Vec<Value>,
    /// The protections' events (8, 16, 17), in the order they were sent.
    pub more: Vec<Value>,
}

impl Done {
    pub fn ok(&self) -> &Done {
        assert!(self.refused.is_none(), "refused: {:?}", self.refused);
        self
    }
    pub fn u64(&self, field: &str) -> u64 {
        let v = &self.ok().result[field];
        v.as_u64()
            .unwrap_or_else(|| panic!("no number {field} in {}", self.result))
    }
    pub fn id(&self) -> u64 {
        self.ok().result.as_u64().unwrap()
    }
}

/// The refusal's own text: what the service aborted with.
pub fn refusal(trace: &TransactionTrace) -> Option<String> {
    let text = trace.error_text()?;
    // The top-level action's abort message is at the end of the node's text.
    Some(match text.rfind("aborted with message: ") {
        Some(at) => text[at + "aborted with message: ".len()..].to_string(),
        None => text,
    })
}

fn collect(traces: &[ActionTrace], out: &mut Vec<Sent>) {
    for t in traces {
        if t.action.service == TOKENS
            && t.action.sender == EX
            && t.action.method == MethodNumber::from("transfer")
        {
            let a: tokens::action_structs::transfer =
                psio::from_pssz(&t.action.rawData).expect("a transfer's arguments");
            let data = if a.data.is_empty() {
                Value::Null
            } else {
                serde_json::from_str(&psio::pjson_json::to_json(&a.data).expect("pjson"))
                    .expect("json")
            };
            out.push(Sent {
                token: a.token_id,
                from: a.from,
                to: a.to,
                amount: a.amount.value,
                memo: a.memo.to_string(),
                data,
            });
        }
        let inner: Vec<ActionTrace> = t
            .inner_traces
            .iter()
            .filter_map(|i| match &i.inner {
                InnerTraceEnum::ActionTrace(a) => Some(a.clone()),
                _ => None,
            })
            .collect();
        collect(&inner, out);
    }
}

pub fn pair_json(p: &Pair) -> Value {
    json!({ "base": p.base, "quote": p.quote })
}

/// An entry's result (rules 4 and 4c), as a vector writes it.
fn enter_json(e: &EnterResult) -> Value {
    json!({
        "shares": e.shares,
        "sold": pair_json(&e.sold),
        "bought": pair_json(&e.bought),
        "fee": e.fee,
        "paidIn": pair_json(&e.paidIn),
        "returned": pair_json(&e.returned),
        "levels": e.levels,
    })
}

/// WHAT AN ACTION THAT NAMES A MARKET ANSWERED (`Outcome`), as a vector
/// writes it: what was asked, done, as `done` writes the action's answer
/// (null for an action that answers nothing); or `{"collected": n}`, a
/// collection only. A refused action: null.
pub fn said<T: Answered>(r: &Pushed<crate::Outcome<T>>, done: impl FnOnce(T) -> Value) -> Value {
    let answer = r.get();
    if let Ok(answer) = &answer {
        plugin_reads(r, answer);
    }
    match answer {
        Ok(crate::Outcome::Done(answer)) => done(answer),
        Ok(crate::Outcome::Collected(n)) => json!({ "collected": n }),
        Err(_) => Value::Null,
    }
}

/// What an action answers where it is done, and THE CLIENT PLUGIN'S OWN
/// TYPE OF IT (`ex_client_plugin::wire`): the plugin does not link the
/// service, so its types of the answers are written a second time there.
pub trait Answered {
    type Wire: ex_client_plugin::wire::Packed;
}
impl Answered for () {
    type Wire = ();
}
impl Answered for TakeResult {
    type Wire = ex_client_plugin::wire::Taken;
}
impl Answered for PlaceResult {
    type Wire = ex_client_plugin::wire::Placed;
}
impl Answered for crate::CancelAllResult {
    type Wire = ex_client_plugin::wire::CancelledAll;
}
impl Answered for EnterResult {
    type Wire = ex_client_plugin::wire::Entered;
}

/// THE PLUGIN READS THE SERVICE'S OWN ANSWER (ONE PLACE, for every action
/// that names a market, of every test of this bench): the bytes the action
/// answered on the chain, read by the plugin's type of that answer and
/// passed through the plugin's one function (`wire::receipt`), say what the
/// service said: done; or collected, not done, with the same count, in a
/// state of its own.
fn plugin_reads<T: Answered>(r: &Pushed<crate::Outcome<T>>, answer: &crate::Outcome<T>) {
    use ex_client_plugin::api::{outcome, state, Receipt};
    use ex_client_plugin::wire;
    let bytes = r.raw().expect("the answer's bytes");
    let read = psio::from_pssz::<wire::Outcome<T::Wire>>(&bytes).map(Some);
    let receipt = wire::receipt(Receipt::applied("tx"), read);
    let said = (
        receipt.state.as_str(),
        receipt.outcome.as_deref(),
        receipt.collected,
    );
    let service_said = match answer {
        crate::Outcome::Done(_) => (state::APPLIED, Some(outcome::DONE), None),
        crate::Outcome::Collected(n) => (state::COLLECTED, None, Some(*n)),
    };
    assert_eq!(
        said, service_said,
        "the plugin's reading of the action's own answer"
    );
}

/// THE BENCH'S PUSHER of `ex`'s actions. As the tester's own, it pushes one
/// action as a transaction and starts a block after it; with `held`, it
/// starts none, so that several actions are of ONE block (one block time:
/// a market's clock steps once in it), and it numbers each transaction
/// (sequenced), so that two of one sender with the same arguments in one
/// block are not one transaction twice.
#[derive(Clone)]
pub struct Pusher<'a> {
    chain: &'a Chain,
    sender: AccountNumber,
    /// The service whose action is pushed: `ex`, or the token service for
    /// a read of its rows.
    service: AccountNumber,
    held: bool,
}

/// What a push answered: the trace, and the action's result read as the
/// method declares it.
pub struct Pushed<T> {
    pub trace: TransactionTrace,
    decode: fn(&[u8]) -> psio::pssz::PsszResult<T>,
}

impl<T> Pushed<T> {
    /// The bytes the action answered, as the service packed them.
    pub fn raw(&self) -> Result<Vec<u8>, String> {
        if let Some(e) = self.trace.error_text() {
            return Err(e);
        }
        let root = self.trace.action_traces.last().ok_or("no trace")?;
        let mut results: Vec<Vec<u8>> = if root.raw_retval.is_empty() {
            Vec::new()
        } else {
            psio::from_pssz(&root.raw_retval).map_err(|e| format!("{e:?}"))?
        };
        Ok(if results.is_empty() {
            Vec::new()
        } else {
            results.swap_remove(0)
        })
    }

    pub fn get(&self) -> Result<T, String> {
        (self.decode)(&self.raw()?).map_err(|e| format!("{e:?}"))
    }
}

pub struct PushedNothing {
    pub trace: TransactionTrace,
}

impl Pusher<'_> {
    fn push<Args: psio::interface::Method>(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> TransactionTrace {
        if !self.held {
            // The tester's own pusher: a block after the push, unless the
            // chain was told to start none.
            let own = ChainPusher {
                chain: self.chain,
                sender: self.sender,
                service: self.service,
            };
            return own.call_returns_nothing(method, args).trace;
        }
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                sender: self.sender,
                service: self.service,
                method,
                rawData: psio::to_pssz(&args).into(),
            }],
            claims: vec![],
        };
        let sequence = self.chain.next_sequence(self.sender);
        self.chain.fill_tapos_sequenced(&mut trx, sequence);
        self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
    }
}

impl Caller for Pusher<'_> {
    type ReturnsNothing = PushedNothing;
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> =
        Pushed<T>;

    fn call_returns_nothing<Args: psio::interface::Method>(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> PushedNothing {
        PushedNothing {
            trace: self.push(method, args),
        }
    }

    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: psio::interface::Method<Result = Ret>,
    >(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> Pushed<Ret> {
        Pushed {
            trace: self.push(method, args),
            decode: Args::result_from_pssz,
        }
    }
}

pub struct Bench {
    /// No block is started after an action of `ex` ([`Pusher`]): the
    /// driver of the vector starts them, one per vector second.
    pub held: bool,
    pub chain: Chain,
    pub issuer: AccountNumber,
    pub accounts: Vec<AccountNumber>,
    /// Every token the bench made or a market made, for the audit.
    pub tokens: Vec<u32>,
    /// The time the tester's trace states for the last action of `ex`
    /// pushed (its first action trace's `total_time`), in nanoseconds.
    pub last_ns: i64,
}

impl Bench {
    pub fn new(chain: Chain) -> Bench {
        Bench::issued_by(chain, "mint")
    }

    /// The same with the issuer's account named.
    pub fn issued_by(chain: Chain, issuer: &str) -> Bench {
        let issuer = acct(issuer);
        chain.new_account(issuer).unwrap();
        Bench {
            held: false,
            chain,
            issuer,
            accounts: Vec::new(),
            tokens: Vec::new(),
            last_ns: 0,
        }
    }

    /// `ex`'s actions, pushed by `sender`.
    pub fn ex(&self, sender: AccountNumber) -> crate::service::Actions<Pusher<'_>> {
        crate::Wrapper::with_caller(Pusher {
            chain: &self.chain,
            sender,
            service: EX,
            held: self.held,
        })
    }

    /// The token service's actions pushed by `sender`, for a READ of its
    /// rows: held, the read starts no block either, so reading does not
    /// end the block the steps are of.
    fn asks(&self, sender: AccountNumber) -> tokens::Actions<Pusher<'_>> {
        tokens::Wrapper::with_caller(Pusher {
            chain: &self.chain,
            sender,
            service: TOKENS,
            held: self.held,
        })
    }

    /// The account of this name, made if it is new. (An account is its
    /// NUMBER. A name the coding does not hold is hashed, and its number
    /// does not give the spelling back: such an account is registered
    /// under its spelling, which is what `AccountName` keeps.)
    pub fn account(&mut self, name: &str) -> AccountNumber {
        let a = acct(name);
        if !self.accounts.contains(&a) {
            let spelled: AccountName = name.parse().unwrap();
            self.chain.new_account(spelled).unwrap();
            self.accounts.push(a);
        }
        a
    }

    /// A token of the issuer `mint`; listable or with no setting at all.
    pub fn token(&mut self, precision: u8, listable: bool) -> u32 {
        let settings = if listable {
            crate::chain::LISTABLE
        } else {
            TokenSettings(0)
        };
        self.token_with(precision, settings.0, 0).unwrap()
    }

    /// A token of the issuer `mint` with these settings and these actions
    /// it may come to route to its issuer.
    pub fn token_with(
        &mut self,
        precision: u8,
        settings: u8,
        may_proxy: u8,
    ) -> Result<u32, String> {
        let precision = Precision::new(precision)
            .map_err(|_| format!("the token service has no precision {precision}"))?;
        let id = tokens::Wrapper::push_from(&self.chain, self.issuer)
            .createWith(
                precision,
                Quantity::from(u64::MAX),
                TokenSettings(settings),
                Proxies(may_proxy),
            )
            .get()
            .map_err(|e| e.to_string())?;
        self.tokens.push(id);
        Ok(id)
    }

    /// The time of the block being built, in seconds.
    pub fn now(&self) -> u32 {
        let status: psibase::StatusRow = self
            .chain
            .kv_get(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .expect("the status row");
        status.current.time.ticks()
    }

    /// The number of the block being built.
    pub fn block(&self) -> u32 {
        let status: psibase::StatusRow = self
            .chain
            .kv_get(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .expect("the status row");
        status.current.blockNum
    }

    /// The issuer's own actions on a token it made.
    pub fn issuer(&self) -> tokens::Actions<psibase::ChainPusher<'_>> {
        tokens::Wrapper::push_from(&self.chain, self.issuer)
    }

    /// Puts `amount` in an account's own balance.
    pub fn give(&self, account: AccountNumber, token: u32, amount: u64) -> Result<(), String> {
        let t = tokens::Wrapper::push_from(&self.chain, account);
        let _ = t.accept(token).trace.error_text();
        // Deposits by others land at once (0, the default: they wait).
        let _ = t.setState(token, 1).trace.error_text();
        if amount == 0 {
            return Ok(());
        }
        let m = tokens::Wrapper::push_from(&self.chain, self.issuer);
        if let Some(e) = m.mint(token, amount.into(), memo("")).trace.error_text() {
            return Err(format!("mint: {e}"));
        }
        match m
            .transfer(
                token,
                Address::own(self.issuer),
                Address::own(account),
                amount.into(),
                memo(""),
                vec![],
                TransferFlags(0),
                Terms(0),
            )
            .trace
            .error_text()
        {
            Some(e) => Err(format!("give: {e}")),
            None => Ok(()),
        }
    }

    /// The person's own transfer between two addresses. (Held, it starts no
    /// block after it, as an action of `ex` does not: a step of a play whose
    /// driver starts the blocks.)
    pub fn transfer(
        &self,
        sender: AccountNumber,
        token: u32,
        from: Address,
        to: Address,
        amount: u64,
    ) -> Option<String> {
        self.asks(sender)
            .transfer(
                token,
                from,
                to,
                amount.into(),
                memo(""),
                vec![],
                TransferFlags(0),
                Terms(0),
            )
            .trace
            .error_text()
    }

    /// `ex.open` and the person's own deposit WALLET -> SPOT.
    pub fn deposit(&self, account: AccountNumber, token: u32, amount: u64) {
        self.open(account, token).ok();
        if amount != 0 {
            let refused = self.transfer(
                account,
                token,
                Address::own(account),
                spot(EX, account),
                amount,
            );
            assert!(
                refused.is_none(),
                "deposit: {refused:?} wallet {} open {:?}",
                self.wallet(account, token),
                self.open(account, token).refused
            );
        }
    }

    /// Mints and deposits: the account's spot row gains `amount`.
    pub fn fund(&self, account: AccountNumber, token: u32, amount: u64) {
        self.give(account, token, amount).unwrap();
        self.deposit(account, token, amount);
    }

    /// What a row holds, asked as one of its parties.
    pub fn at(&self, token: u32, address: Address) -> u64 {
        self.asks(address.trustee)
            .getEscrow(token, address)
            .get()
            .unwrap()
            .amount
            .value
    }
    /// The terms a row is on.
    pub fn terms(&self, token: u32, address: Address) -> u8 {
        self.asks(address.trustee)
            .getEscrow(token, address)
            .get()
            .unwrap()
            .terms
            .0
    }
    pub fn spot(&self, account: AccountNumber, token: u32) -> u64 {
        self.at(token, spot(EX, account))
    }
    pub fn wallet(&self, account: AccountNumber, token: u32) -> u64 {
        self.asks(account)
            .getBalance(token, account)
            .get()
            .map(|q| q.value)
            .unwrap_or(0)
    }

    pub fn done(&mut self, trace: TransactionTrace, result: Value) -> Done {
        self.last_ns = trace
            .action_traces
            .first()
            .map_or(0, |a| a.total_time.ticks());
        let refused = refusal(&trace);
        let mut sent = Vec::new();
        if refused.is_none() {
            collect(&trace.action_traces, &mut sent);
        }
        // (The pusher starts a new block after every push, reads too. Held,
        // it starts none: the events of a block are read when it is over.)
        let all = super::events::taken(&self.chain);
        let events = super::events::stage1(&all);
        let more = all.into_iter().filter(|e| !events.contains(e)).collect();
        Done {
            refused,
            result,
            sent,
            events,
            more,
        }
    }

    pub fn open(&self, sender: AccountNumber, token: u32) -> Done {
        let r = self.ex(sender).open(token);
        Done {
            refused: refusal(&r.trace),
            result: Value::Null,
            sent: Vec::new(),
            events: super::events::stage1(&super::events::taken(&self.chain)),
            more: Vec::new(),
        }
    }

    pub fn create_market(
        &mut self,
        sender: AccountNumber,
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        fee_ppm: u32,
    ) -> Done {
        self.create_market_named(
            sender,
            base,
            quote,
            base_amount,
            quote_amount,
            fee_ppm,
            None,
            None,
        )
    }

    /// `createMarket` with the two names (none: the argument is none).
    #[allow(clippy::too_many_arguments)]
    pub fn create_market_named(
        &mut self,
        sender: AccountNumber,
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        fee_ppm: u32,
        base_name: Option<&str>,
        quote_name: Option<&str>,
    ) -> Done {
        let name = |n: Option<&str>| n.map(|n| psio::pssz::BoundedString(n.to_string()));
        let r = self.ex(sender).createMarket(
            base,
            quote,
            base_amount,
            quote_amount,
            fee_ppm,
            name(base_name),
            name(quote_name),
        );
        let result = r.get().map(|id| json!(id)).unwrap_or(Value::Null);
        if r.trace.error_text().is_none() {
            let share = self.market(result.as_u64().unwrap() as u32).share_token;
            self.tokens.push(share);
        }
        self.done(r.trace, result)
    }

    /// A `createMarket` whose name is longer than its type's bound: it
    /// CANNOT BE PACKED, which is shown here (the packing refuses the
    /// arguments), and nothing is pushed. Answered as the refusal the
    /// vectors call `bad name`.
    pub fn unpackable(&mut self, names: [Option<&str>; 2]) -> Done {
        let name = |n: Option<&str>| n.map(|n| psio::pssz::BoundedString(n.to_string()));
        let args: (u32, u32, u64, u64, u32, crate::Name, crate::Name) =
            (1, 2, 1, 1, 0, name(names[0]), name(names[1]));
        let refusal = psio::try_to_pssz(&args).expect_err("a name over the bound was packed");
        assert!(
            refusal.to_string().contains("BoundedString overflow"),
            "{refusal}"
        );
        Done {
            refused: Some("bad name".into()),
            result: Value::Null,
            sent: Vec::new(),
            events: Vec::new(),
            more: Vec::new(),
        }
    }

    /// `createMarket` WITH THE FIVE ARGUMENTS ALONE in its body (the two
    /// names are optional and last), in one transaction made by hand.
    pub fn create_market_five(
        &mut self,
        sender: AccountNumber,
        (base, quote, base_amount, quote_amount, fee_ppm): (u32, u32, u64, u64, u32),
    ) -> (Vec<u8>, Option<String>) {
        let body = psio::to_pssz(&(base, quote, base_amount, quote_amount, fee_ppm));
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                sender,
                service: EX,
                method: MethodNumber::from("createMarket"),
                rawData: body.clone().into(),
            }],
            claims: vec![],
        };
        let sequence = self.chain.next_sequence(sender);
        self.chain.fill_tapos_sequenced(&mut trx, sequence);
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });
        (body, refusal(&trace))
    }

    pub fn enter_pool(
        &mut self,
        sender: AccountNumber,
        market: u32,
        base: u64,
        quote: u64,
        at_least: u64,
    ) -> Done {
        let r = self.ex(sender).enterPool(market, base, quote, at_least);
        let result = said(&r, |e| enter_json(&e));
        self.done(r.trace, result)
    }

    /// Rule 4c: the entry that takes the proportion itself. Its result is
    /// rule 4's.
    pub fn enter_in_proportion(
        &mut self,
        sender: AccountNumber,
        market: u32,
        token: u32,
        amount: u64,
        at_most: u64,
    ) -> Done {
        let r = self
            .ex(sender)
            .enterInProportion(market, token, amount, at_most);
        let result = said(&r, |e| enter_json(&e));
        self.done(r.trace, result)
    }

    /// Rule 4b, the read: its answer, and like any action what `ex` sent
    /// and said in it (nothing).
    pub fn in_proportion(
        &mut self,
        sender: AccountNumber,
        market: u32,
        token: u32,
        amount: u64,
    ) -> Done {
        let r = self.ex(sender).inProportion(market, token, amount);
        let result = r.get().map(|other| json!(other)).unwrap_or(Value::Null);
        self.done(r.trace, result)
    }

    /// ONE transaction of several actions: the transfers `ex` sent and the
    /// events it emitted over all of them, and what each action returned,
    /// packed, in the actions' order.
    pub fn push_all(&mut self, actions: Vec<Action>) -> (Done, Vec<Vec<u8>>) {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        self.chain.fill_tapos(&mut trx, 2);
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });
        let returned = trace
            .action_traces
            .last()
            .filter(|root| !root.raw_retval.is_empty())
            .map(|root| {
                psio::from_pssz::<Vec<Vec<u8>>>(&root.raw_retval).expect("the actions' results")
            })
            .unwrap_or_default();
        // A push by hand starts no block after it, and events are read of finished blocks.
        self.chain.start_block();
        (self.done(trace, Value::Null), returned)
    }

    pub fn exit_pool(
        &mut self,
        sender: AccountNumber,
        market: u32,
        shares: u64,
        at_least: Pair,
    ) -> Done {
        let r = self.ex(sender).exitPool(market, shares, at_least);
        let result = said(&r, |()| Value::Null);
        self.done(r.trace, result)
    }

    pub fn place_limit(&mut self, sender: AccountNumber, order: OrderInput) -> Done {
        let r = self.ex(sender).placeLimit(order);
        let result = said(
            &r,
            |p: PlaceResult| json!({ "order": p.order, "base": p.base, "quote": p.quote, "fee": p.fee, "restsAt": p.restsAt.map(|g| json!({ "m": g.m, "x": g.x })), "rested": p.rested, "returned": p.returned, "borrowed": p.borrowed, "repaid": p.repaid, "covers": p.covers }),
        );
        self.done(r.trace, result)
    }

    /// A post-only order of `amount` base at the price `quote / base`.
    pub fn post(
        &mut self,
        sender: AccountNumber,
        market: u32,
        side: u8,
        amount: u64,
        limit: Ratio,
    ) -> Done {
        self.place_limit(
            sender,
            OrderInput {
                market,
                mode: 0,
                side,
                amount,
                limit,
                kind: 1,
            },
        )
    }

    pub fn cancel(&mut self, sender: AccountNumber, order: u64) -> Done {
        let r = self.ex(sender).cancel(order);
        let result = said(&r, |()| Value::Null);
        self.done(r.trace, result)
    }

    pub fn cancel_all(&mut self, sender: AccountNumber, market: u32) -> Done {
        let r = self.ex(sender).cancelAll(market);
        let result = said(&r, |c| json!({ "cancelled": c.cancelled, "more": c.more }));
        self.done(r.trace, result)
    }

    pub fn claim(&mut self, sender: AccountNumber, order: u64) -> Done {
        let r = self.ex(sender).claim(order);
        self.done(r.trace, Value::Null)
    }

    pub fn take(
        &mut self,
        sender: AccountNumber,
        market: u32,
        mode: u8,
        side: u8,
        amount: u64,
        worst: Ratio,
        at_least: u64,
    ) -> Done {
        let r = self
            .ex(sender)
            .take(market, mode, side, amount, worst, at_least);
        let result = said(&r, |t: TakeResult| {
            json!({
                "base": t.base,
                "quote": t.quote,
                "fee": t.fee,
                "levels": t.levels,
                "stopped": t.stopped,
                "surcharge": t.surcharge,
                "borrowed": t.borrowed,
                "repaid": t.repaid,
                "covers": t.covers,
            })
        });
        self.done(r.trace, result)
    }

    pub fn set_max_levels(&mut self, sender: AccountNumber, n: u32) -> Done {
        let r = self.ex(sender).setMaxLevels(n);
        self.done(r.trace, Value::Null)
    }

    pub fn poke(&mut self, sender: AccountNumber, market: u32) -> Done {
        let r = self.ex(sender).poke(market);
        let result = said(&r, |()| Value::Null);
        self.done(r.trace, result)
    }

    pub fn set_open(&mut self, sender: AccountNumber, bits: u32) -> Done {
        let r = self.ex(sender).setOpen(bits);
        self.done(r.trace, Value::Null)
    }

    pub fn set_params(
        &mut self,
        sender: AccountNumber,
        market: u32,
        params: crate::MarginParams,
    ) -> Done {
        let r = self.ex(sender).setParams(market, params);
        let result = said(&r, |()| Value::Null);
        self.done(r.trace, result)
    }

    /// A market's clock row, as it lies.
    pub fn clock(&self, market: u32) -> Option<ClockRow> {
        self.chain
            .open::<ClockRow, ClockTable>()
            .get_index_pk()
            .get(&market)
    }

    /// A market's surcharge pots: (base, quote), nothing where no row lies.
    pub fn pots(&self, market: u32) -> (u64, u64) {
        self.chain
            .open::<SurchargeRow, SurchargeTable>()
            .get_index_pk()
            .get(&market)
            .map_or((0, 0), |r| (r.base, r.quote))
    }

    /// A token's debt in a market: its row, as it lies.
    pub fn debt(&self, market: u32, token: u32) -> Option<DebtRow> {
        self.chain
            .open::<DebtRow, DebtTable>()
            .get_index_pk()
            .get(&(market, token))
    }

    /// An account's position in a market: its row, as it lies.
    pub fn position(&self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        self.chain
            .open::<PositionRow, PositionTable>()
            .get_index_pk()
            .get(&(account, market))
    }

    /// What the covered have not handed over of a token of a market, and
    /// what the pool's row owes the row the orders are paid from: the row,
    /// as it lies.
    pub fn owed(&self, market: u32, token: u32) -> Option<OwedRow> {
        self.chain
            .open::<OwedRow, OwedTable>()
            .get_index_pk()
            .get(&(market, token))
    }

    /// A market's figures: its row, as it lies.
    pub fn params(&self, market: u32) -> Option<crate::MarginParams> {
        self.chain
            .open::<ParamsRow, ParamsTable>()
            .get_index_pk()
            .get(&market)
            .map(|r| r.params)
    }

    /// The protections' one row (none: nobody has set anything).
    pub fn config2(&self) -> Option<Config2Row> {
        self.chain
            .open::<Config2Row, Config2Table>()
            .get_index_pk()
            .get(&())
    }

    pub fn set_min_take(&mut self, sender: AccountNumber, n: u64) -> Done {
        let r = self.ex(sender).setMinTake(n);
        self.done(r.trace, Value::Null)
    }

    // `ex`'s own rows, read from its tables.

    pub fn market(&self, id: u32) -> MarketRow {
        self.chain
            .open::<MarketRow, MarketTable>()
            .get_index_pk()
            .get(&id)
            .expect("the market")
    }
    pub fn pool(&self, id: u32) -> PoolRow {
        self.chain
            .open::<PoolRow, PoolTable>()
            .get_index_pk()
            .get(&id)
            .expect("the pool")
    }
    pub fn markets(&self) -> Vec<MarketRow> {
        self.chain
            .open::<MarketRow, MarketTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    pub fn gens(&self) -> Vec<GenRow> {
        self.chain
            .open::<GenRow, GenTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    pub fn orders(&self) -> Vec<OrderRow> {
        self.chain
            .open::<OrderRow, OrderTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    pub fn order(&self, id: u64) -> Option<OrderRow> {
        self.chain
            .open::<OrderRow, OrderTable>()
            .get_index_pk()
            .get(&id)
    }
    pub fn book(&self) -> Vec<BookRow> {
        self.chain
            .open::<BookRow, BookTable>()
            .get_index_pk()
            .iter()
            .collect()
    }

    /// Everything a refused action must leave as it was: `ex`'s rows and
    /// every row of the token service that `ex` or an account holds.
    pub fn picture(&self) -> String {
        let mut out = format!(
            "{:?}\n{:?}\n{:?}\n{:?}\n",
            self.markets(),
            self.gens(),
            self.orders(),
            self.book()
        );
        for m in self.markets() {
            out += &format!("{:?}\n", self.pool(m.id));
        }
        for t in &self.tokens {
            for a in &self.accounts {
                out += &format!("{t} {a} {} {}\n", self.spot(*a, *t), self.wallet(*a, *t));
            }
        }
        out
    }

    /// THE AUDIT: I1 to I6 of `actions.md`, the token service's rows
    /// against `ex`'s own figures. Every difference, in words.
    pub fn audit(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let gens = self.gens();
        for m in self.markets() {
            let p = self.pool(m.id);
            // I1: the pool's rows are reserve plus fee pot plus surcharge pot.
            let (has_base, has_quote) = (
                self.at(m.base, pool_row(EX, m.id)),
                self.at(m.quote, pool_row(EX, m.id)),
            );
            let (sx, sy) = self.pots(m.id);
            // Margin, part 2: less what the row has lent, which is the
            // debt without the interest charged and the payments' rounding:
            // `(sd - earned - residual) / 2^32`, a whole number of atoms.
            let lent = |token: u32| {
                self.debt(m.id, token).map_or(0, |d| {
                    let out = d.sd as i128 - d.earned as i128 - d.residual as i128;
                    if out & ((1 << 32) - 1) != 0 {
                        panic!(
                            "market {} token {token}: what is lent is no whole number of atoms",
                            m.id
                        );
                    }
                    out >> 32
                })
            };
            // Margin, part 3: less what the covered have not handed over
            // (`OwedRow.owed`), and with what the row has yet to pass on to
            // the row the orders are paid from (`OwedRow.paid_due`).
            let waits = |token: u32| {
                let row = self.owed(m.id, token);
                row.map_or((0, 0), |o| (o.owed, o.paid_due))
            };
            let more = |token: u32| waits(token).1 as i128 - waits(token).0 - lent(token);
            let says = (
                (p.x + p.fx + sx) as i128 + more(m.base),
                (p.y + p.fy + sy) as i128 + more(m.quote),
            );
            if (has_base as i128, has_quote as i128) != says {
                faults.push(format!(
                    "I1 market {}: POOL holds ({has_base}, {has_quote}), the figures say ({}, {})",
                    m.id, says.0, says.1
                ));
            }
            // I3: PAID holds what is unclaimed, which is the sum of `due`.
            let paid = (
                self.at(m.base, paid_row(EX, m.id)),
                self.at(m.quote, paid_row(EX, m.id)),
            );
            // (With what the pool's row still owes it for a cover's purchases.)
            let paid = (paid.0 + waits(m.base).1, paid.1 + waits(m.quote).1);
            let due = |side: u8| {
                gens.iter()
                    .filter(|g| g.market == m.id && g.side == side)
                    .map(|g| g.due)
                    .sum::<u64>()
            };
            // A bid generation's proceeds are base, an ask generation's quote.
            let summed = (due(math::BID), due(math::ASK));
            if paid != (p.unclaimed_base, p.unclaimed_quote) || summed != paid {
                faults.push(format!("I3 market {}: PAID holds {paid:?}, unclaimed ({}, {}), the generations' due {summed:?}", m.id, p.unclaimed_base, p.unclaimed_quote));
            }
            // I5: the share token's supply is T. I4: ISSUER holds nothing.
            let share = self
                .asks(EX)
                .getToken(m.share_token)
                .get()
                .unwrap()
                .expect("the share token");
            if share.issued - share.retired != p.t {
                faults.push(format!(
                    "I5 market {}: supply {}, T {}",
                    m.id,
                    share.issued - share.retired,
                    p.t
                ));
            }
            let own = self
                .asks(EX)
                .getBalance(m.share_token, EX)
                .get()
                .map(|q| q.value)
                .unwrap_or(0);
            if own != 0 {
                faults.push(format!("I4 market {}: ISSUER holds {own} shares", m.id));
            }
            // I6: no reserve is empty.
            if p.x < math::MIN_RESERVE || p.y < math::MIN_RESERVE {
                faults.push(format!(
                    "I6 market {}: reserves ({}, {}): one is empty",
                    m.id, p.x, p.y
                ));
            }
            // I6: the pool never holds less than its kept product asks.
            if (p.x as u128 * p.y as u128) < p.k {
                faults.push(format!(
                    "I6 market {}: X * Y of ({}, {}) is under the kept product {}",
                    m.id, p.x, p.y, p.k
                ));
            }
        }
        // I2: a level's row holds the sum of R over its generations.
        let mut levels: BTreeMap<(u32, u8, u32), u64> = BTreeMap::new();
        for g in &gens {
            *levels.entry((g.market, g.side, g.rank)).or_default() += g.r;
        }
        let markets: BTreeMap<u32, MarketRow> =
            self.markets().into_iter().map(|m| (m.id, m)).collect();
        for ((market, side, rank), r) in levels {
            let m = &markets[&market];
            let token = if side == math::BID { m.quote } else { m.base };
            let has = self.at(token, level_row(EX, market, side, rank));
            if has != r {
                faults.push(format!("I2 market {market} side {side} rank {rank}: LEVEL holds {has}, the generations {r}"));
            }
        }
        // Each order is of a generation that exists, and a generation
        // counts exactly its orders.
        let mut counted: BTreeMap<(u32, u8, u32, u32), (u32, u128)> = BTreeMap::new();
        for o in self.orders() {
            let e = counted.entry((o.market, o.side, o.rank, o.g)).or_default();
            e.0 += 1;
            e.1 += o.s;
        }
        for g in &gens {
            let (n, s) = counted
                .remove(&(g.market, g.side, g.rank, g.g))
                .unwrap_or_default();
            if n != g.n || (g.open && s != g.s) || (!g.open && s > g.s) {
                faults.push(format!("generation {:?}: {n} orders with {s} shares", g));
            }
        }
        if !counted.is_empty() {
            faults.push(format!("orders of no generation: {counted:?}"));
        }
        faults
    }

    /// The audit must find nothing.
    pub fn sound(&self) {
        let faults = self.audit();
        assert!(faults.is_empty(), "the audit: {faults:#?}");
    }

    /// I4, S1: no transfer out of a spot row but in its beneficiary's own action.
    pub fn s1(sender: AccountNumber, done: &Done) -> Vec<String> {
        done.sent
            .iter()
            .filter(|s| {
                s.from.trustee == EX
                    && s.from.kind.0 == crate::rules::KIND_SPOT
                    && s.from.beneficiary != sender
            })
            .map(|s| {
                format!(
                    "S1: {} taken from {} in an action of {sender}",
                    s.amount,
                    address_text(&s.from)
                )
            })
            .collect()
    }
}
