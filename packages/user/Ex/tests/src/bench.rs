//! A test chain with the real token service and `ex`: tokens, funded
//! accounts, every action pushed with its trace kept, the transfers `ex`
//! sent read from that trace, and the AUDIT: after every action the token
//! service's rows must equal `ex`'s own figures (I1 to I6 of `actions.md`).

use crate::math;
use crate::rules::queue::wide;
use crate::rules::{level_row, paid_row, pool_row, queue_row, spot};
use crate::tables::*;
use crate::{EnterResult, OrderInput, Pair, PlaceResult, Ratio, TakeResult};
use ex_model::wide::{w, W};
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
    pub events: Vec<Value>,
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

pub(super) fn collect(traces: &[ActionTrace], out: &mut Vec<Sent>) {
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

pub struct Bench {
    pub chain: Chain,
    pub issuer: AccountNumber,
    pub accounts: Vec<AccountNumber>,
    /// Every token the bench made or a market made, for the audit.
    pub tokens: Vec<u32>,
    /// The token service is read WITHOUT a transaction (the node's own
    /// run of the read against the block being built): for a driver that
    /// keeps several steps in one block, where a pushed read would be one
    /// more transaction of that block.
    pub in_block: bool,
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
            chain,
            issuer,
            accounts: Vec::new(),
            tokens: Vec::new(),
            in_block: false,
        }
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

    /// The person's own transfer between two addresses.
    pub fn transfer(
        &self,
        sender: AccountNumber,
        token: u32,
        from: Address,
        to: Address,
        amount: u64,
    ) -> Option<String> {
        tokens::Wrapper::push_from(&self.chain, sender)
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

    /// A read of a service against the block being built, with no
    /// transaction: its result, or the text it failed with.
    pub fn read<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
        &self,
        action: Action,
    ) -> Result<T, String> {
        let trace = self.chain.run_action(RunMode::RPC, false, action);
        match trace.error_text() {
            Some(e) => Err(e),
            None => psio::from_pssz::<T>(&trace.action_traces[0].raw_retval)
                .map_err(|e| format!("{e:?}")),
        }
    }

    /// The row at an address, asked as one of its parties.
    pub fn escrow(&self, token: u32, address: Address) -> tokens::Escrow {
        if self.in_block {
            self.read(tokens::Wrapper::pack_from(address.trustee).getEscrow(token, address))
                .unwrap()
        } else {
            tokens::Wrapper::push_from(&self.chain, address.trustee)
                .getEscrow(token, address)
                .get()
                .unwrap()
        }
    }
    /// What a row holds.
    pub fn at(&self, token: u32, address: Address) -> u64 {
        self.escrow(token, address).amount.value
    }
    /// The terms a row is on.
    pub fn terms(&self, token: u32, address: Address) -> u8 {
        self.escrow(token, address).terms.0
    }
    pub fn spot(&self, account: AccountNumber, token: u32) -> u64 {
        self.at(token, spot(EX, account))
    }
    pub fn wallet(&self, account: AccountNumber, token: u32) -> u64 {
        if self.in_block {
            return self
                .read::<Quantity>(tokens::Wrapper::pack_from(account).getBalance(token, account))
                .map(|q| q.value)
                .unwrap_or(0);
        }
        tokens::Wrapper::push_from(&self.chain, account)
            .getBalance(token, account)
            .get()
            .map(|q| q.value)
            .unwrap_or(0)
    }
    /// A token as the token service has it.
    pub fn token_row(&self, token: u32) -> tokens::TokenRow {
        if self.in_block {
            return self
                .read::<Option<tokens::TokenRow>>(tokens::Wrapper::pack_from(EX).getToken(token))
                .unwrap()
                .expect("the token");
        }
        tokens::Wrapper::push_from(&self.chain, EX)
            .getToken(token)
            .get()
            .unwrap()
            .expect("the token")
    }

    fn done(&mut self, trace: TransactionTrace, result: Value) -> Done {
        let refused = refusal(&trace);
        let mut sent = Vec::new();
        if refused.is_none() {
            collect(&trace.action_traces, &mut sent);
        }
        let events = super::events::taken(&self.chain);
        // (The pusher starts a new block after every push, reads too.)
        Done {
            refused,
            result,
            sent,
            events,
        }
    }

    pub fn open(&self, sender: AccountNumber, token: u32) -> Done {
        let r = crate::Wrapper::push_from(&self.chain, sender).open(token);
        Done {
            refused: refusal(&r.trace),
            result: Value::Null,
            sent: Vec::new(),
            events: super::events::taken(&self.chain),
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
        let r = crate::Wrapper::push_from(&self.chain, sender).createMarket(
            base,
            quote,
            base_amount,
            quote_amount,
            fee_ppm,
        );
        let result = r.get().map(|id| json!(id)).unwrap_or(Value::Null);
        if r.trace.error_text().is_none() {
            let share = self.market(result.as_u64().unwrap() as u32).share_token;
            self.tokens.push(share);
        }
        self.done(r.trace, result)
    }

    pub fn enter_pool(
        &mut self,
        sender: AccountNumber,
        market: u32,
        base: u64,
        quote: u64,
        at_least: u64,
    ) -> Done {
        let r =
            crate::Wrapper::push_from(&self.chain, sender).enterPool(market, base, quote, at_least);
        let result = r.get().map(|e| enter_json(&e)).unwrap_or(Value::Null);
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
        let r = crate::Wrapper::push_from(&self.chain, sender)
            .enterInProportion(market, token, amount, at_most);
        let result = r.get().map(|e| enter_json(&e)).unwrap_or(Value::Null);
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
        let r = crate::Wrapper::push_from(&self.chain, sender).inProportion(market, token, amount);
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
        let r = crate::Wrapper::push_from(&self.chain, sender).exitPool(market, shares, at_least);
        self.done(r.trace, Value::Null)
    }

    pub fn place_limit(&mut self, sender: AccountNumber, order: OrderInput) -> Done {
        let r = crate::Wrapper::push_from(&self.chain, sender).placeLimit(order);
        let result = r
            .get()
            .map(|p: PlaceResult| json!({ "order": p.order, "base": p.base, "quote": p.quote, "fee": p.fee, "restsAt": p.restsAt.map(|g| json!({ "m": g.m, "x": g.x })), "rested": p.rested, "returned": p.returned }))
            .unwrap_or(Value::Null);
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
        let r = crate::Wrapper::push_from(&self.chain, sender).cancel(order);
        self.done(r.trace, Value::Null)
    }

    pub fn cancel_all(&mut self, sender: AccountNumber, market: u32) -> Done {
        let r = crate::Wrapper::push_from(&self.chain, sender).cancelAll(market);
        let result = r
            .get()
            .map(|c| json!({ "cancelled": c.cancelled, "more": c.more }))
            .unwrap_or(Value::Null);
        self.done(r.trace, result)
    }

    pub fn claim(&mut self, sender: AccountNumber, order: u64) -> Done {
        let r = crate::Wrapper::push_from(&self.chain, sender).claim(order);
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
        let r = crate::Wrapper::push_from(&self.chain, sender)
            .take(market, mode, side, amount, worst, at_least);
        let result = r.get().map(|t: TakeResult| json!({ "base": t.base, "quote": t.quote, "fee": t.fee, "levels": t.levels })).unwrap_or(Value::Null);
        self.done(r.trace, result)
    }

    pub fn set_max_levels(&mut self, sender: AccountNumber, n: u32) -> Done {
        let r = crate::Wrapper::push_from(&self.chain, sender).setMaxLevels(n);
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

    // Stage 2's rows.

    pub fn config2(&self) -> Config2Row {
        self.chain
            .open::<Config2Row, Config2Table>()
            .get_index_pk()
            .get(&())
            .unwrap_or(Config2Row {
                open: 0,
                borrow_since: 0,
                defaults: crate::MarginParams::DEFAULTS,
            })
    }
    pub fn params(&self, market: u32) -> Option<crate::MarginParams> {
        self.chain
            .open::<ParamsRow, ParamsTable>()
            .get_index_pk()
            .get(&market)
            .map(|r| r.params)
    }
    pub fn clock(&self, market: u32) -> Option<ClockRow> {
        self.chain
            .open::<ClockRow, ClockTable>()
            .get_index_pk()
            .get(&market)
    }
    pub fn positions(&self) -> Vec<PositionRow> {
        self.chain
            .open::<PositionRow, PositionTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    pub fn position(&self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        self.chain
            .open::<PositionRow, PositionTable>()
            .get_index_pk()
            .get(&(account, market))
    }
    pub fn queue(&self, market: u32) -> Option<QueueRow> {
        self.chain
            .open::<QueueRow, QueueTable>()
            .get_index_pk()
            .get(&market)
    }
    pub fn qgen(&self, market: u32, g: u32) -> Option<QGenRow> {
        self.chain
            .open::<QGenRow, QGenTable>()
            .get_index_pk()
            .get(&(market, g))
    }
    /// A market's generations that have a row, oldest first.
    pub fn qgens(&self, market: u32) -> Vec<QGenRow> {
        self.chain
            .open::<QGenRow, QGenTable>()
            .get_index_pk()
            .range((market, 0)..=(market, u32::MAX))
            .collect()
    }
    pub fn exits(&self) -> Vec<ExitRow> {
        self.chain
            .open::<ExitRow, ExitTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    pub fn exit(&self, account: AccountNumber, market: u32) -> Option<ExitRow> {
        self.chain
            .open::<ExitRow, ExitTable>()
            .get_index_pk()
            .get(&(account, market))
    }
    /// What an account's two margin rows of a market hold (base, quote).
    pub fn margin(&self, account: AccountNumber, m: &MarketRow) -> [u64; 2] {
        let at = crate::rules::margin_row(EX, account, m.id);
        [self.at(m.base, at), self.at(m.quote, at)]
    }
    /// What is owed of the two tokens of a market (base, quote). A market
    /// without the rows (made before the build that has them, and not yet
    /// stepped) owes nothing.
    pub fn debts(&self, market: u32) -> [DebtRow; 2] {
        let table = self.chain.open::<DebtRow, DebtTable>();
        [0u8, 1].map(|t| {
            table
                .get_index_pk()
                .get(&(market, t))
                .unwrap_or(crate::rules::debt::no_debt(market, t))
        })
    }
    /// 2e: every generation's lend figures, by market, side, rank, generation.
    pub fn lend_gens(&self) -> Vec<LendGenRow> {
        self.chain
            .open::<LendGenRow, LendGenTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    /// 2e: the lend figures of every order of kind LEND, by order.
    pub fn lend_orders(&self) -> Vec<LendOrderRow> {
        self.chain
            .open::<LendOrderRow, LendOrderTable>()
            .get_index_pk()
            .iter()
            .collect()
    }
    pub fn lend_order(&self, id: u64) -> Option<LendOrderRow> {
        self.chain
            .open::<LendOrderRow, LendOrderTable>()
            .get_index_pk()
            .get(&id)
    }
    /// THE LEND INDEX of a side as the service reads it (its entries with
    /// `SL > 0`, by rank then generation): the index is read, no row is
    /// scanned.
    pub fn lend_index(&self, market: u32, side: u8) -> Vec<LendGenRow> {
        self.chain
            .open::<LendGenRow, LendGenTable>()
            .get_index::<(u32, u8, u8, u32, u32)>(1)
            .range((market, side, 1, 0, 0)..=(market, side, 1, u32::MAX, u32::MAX))
            .collect()
    }
    /// The first entry of the weakest index for a market and the place of
    /// a token (0 base, 1 quote): what the service reads as `weakest(t)`.
    pub fn weakest(&self, market: u32, t: u8) -> Option<PositionRow> {
        let (first, last) = (AccountNumber::new(0), AccountNumber::new(u64::MAX));
        self.chain
            .open::<PositionRow, PositionTable>()
            .get_index::<(u32, u8, u128, AccountNumber)>(1)
            .range((market, t, 0, first)..=(market, t, u128::MAX, last))
            .next()
    }
    /// The weakest index's entries of a market and the place of a token
    /// from one `(key, account)` to another, both within, in the index's
    /// order: the index is read, no row is scanned.
    pub fn weak_range(
        &self,
        market: u32,
        t: u8,
        from: (u128, AccountNumber),
        to: (u128, AccountNumber),
    ) -> Vec<PositionRow> {
        self.chain
            .open::<PositionRow, PositionTable>()
            .get_index::<(u32, u8, u128, AccountNumber)>(1)
            .range((market, t, from.0, from.1)..=(market, t, to.0, to.1))
            .collect()
    }

    /// THE AUDIT OF STAGE 2's ROWS (`actions-2.md` section 2), as far as
    /// this build goes. I9: a margin row holds at least what `ex` has
    /// counted of it. D14: a margin row that exists is on 0x25. I7: the
    /// debt shares of a market's positions against its debt rows, one
    /// token owed at most, none of it held; and the weakest index against
    /// a walk over every position. I15 and I11 ([`Bench::audit_lend`]).
    pub fn audit2(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let markets: BTreeMap<u32, MarketRow> =
            self.markets().into_iter().map(|m| (m.id, m)).collect();
        for p in self.positions() {
            let Some(m) = markets.get(&p.market) else {
                faults.push(format!("a position of no market: {p:?}"));
                continue;
            };
            let has = self.margin(p.account, m);
            if has[0] < p.held_base || has[1] < p.held_quote {
                faults.push(format!(
                    "I9 {} in market {}: the margin rows hold {has:?}, counted ({}, {})",
                    p.account, p.market, p.held_base, p.held_quote
                ));
            }
            // I7: a position owes one token at most, and holds none of the token it owes (M2).
            if p.ds_base > 0 && p.ds_quote > 0 {
                faults.push(format!(
                    "I7: {} owes both tokens of market {}",
                    p.account, p.market
                ));
            }
            if (p.ds_base > 0 && p.held_base > 0) || (p.ds_quote > 0 && p.held_quote > 0) {
                faults.push(format!(
                    "I7 (M2): {} holds the token it owes in market {}: {p:?}",
                    p.account, p.market
                ));
            }
            if (
                p.held_base,
                p.held_quote,
                p.ds_base,
                p.ds_quote,
                p.lend_orders,
                p.due_base,
                p.due_quote,
            ) == (0, 0, 0, 0, 0, 0, 0)
            {
                faults.push(format!("a position that is all zero has a row: {p:?}"));
            }
        }
        for m in markets.values() {
            for a in &self.accounts {
                let at = crate::rules::margin_row(EX, *a, m.id);
                for token in [m.base, m.quote] {
                    let row = self.escrow(token, at);
                    if row.exists && row.terms.0 != crate::rules::TERMS_MARGIN {
                        faults.push(format!(
                            "D14: the margin row {} of token {token} is on terms {}",
                            address_text(&at),
                            row.terms.0
                        ));
                    }
                }
            }
        }
        // I7: `DS` is the positions' debt shares, and there is debt exactly where there are shares. THE WEAKEST
        // INDEX: its first entry of a token is the position a walk over every position finds, by the collateral
        // a debt share (the model's `rkey`) and then the account number.
        let positions = self.positions();
        for m in markets.values() {
            let debts = self.debts(m.id);
            for t in 0..2usize {
                let owing: Vec<(u128, AccountNumber, u128)> = positions
                    .iter()
                    .filter(|p| p.market == m.id)
                    .map(|p| {
                        let (ds, c) = if t == 0 {
                            (p.ds_base, p.held_quote)
                        } else {
                            (p.ds_quote, p.held_base)
                        };
                        (ex_model::debt::rkey(c, ds), p.account, ds)
                    })
                    .filter(|(_, _, ds)| *ds > 0)
                    .collect();
                let shares: u128 = owing.iter().map(|o| o.2).sum();
                let d = &debts[t];
                // I19: `DUE[t]` is the sum of what the market's positions are due from the pool, to the atom.
                let due: u128 = positions
                    .iter()
                    .filter(|p| p.market == m.id)
                    .map(|p| [p.due_base, p.due_quote][t] as u128)
                    .sum();
                if due != d.due as u128 {
                    faults.push(format!(
                        "I19 market {} token {t}: DUE is {}, the positions are due {due}",
                        m.id, d.due
                    ));
                }
                if shares != d.ds || (d.ds > 0) != (d.sd > 0) {
                    faults.push(format!(
                        "I7 market {} token {t}: SD {} with DS {}; the positions hold {shares} debt shares",
                        m.id, d.sd, d.ds
                    ));
                }
                let walked = owing.iter().min_by_key(|o| (o.0, o.1.value)).map(|o| o.1);
                let indexed = self.weakest(m.id, t as u8).map(|p| p.account);
                if walked != indexed {
                    faults.push(format!(
                        "the weakest index, market {} token {t}: its first entry is {indexed:?}; a walk over the positions finds {walked:?}",
                        m.id
                    ));
                }
                // EVERY position owing the token stands in the index AT EXACTLY THE MODEL'S KEY (the index is
                // asked for that one key: a first entry alone agrees with a wrong key wherever the account
                // numbers break the tie the same way), and the index holds no entry more.
                for (key, account, _) in &owing {
                    let at = (*key, *account);
                    let found: Vec<AccountNumber> = self
                        .weak_range(m.id, t as u8, at, at)
                        .iter()
                        .map(|p| p.account)
                        .collect();
                    if found != [*account] {
                        faults.push(format!(
                            "the weakest index, market {} token {t}: {account} is not at its key {key} (its collateral a debt share); the index has {found:?} there",
                            m.id
                        ));
                    }
                }
                let entries = self
                    .weak_range(
                        m.id,
                        t as u8,
                        (0, AccountNumber::new(0)),
                        (u128::MAX, AccountNumber::new(u64::MAX)),
                    )
                    .len();
                if entries != owing.len() {
                    faults.push(format!(
                        "the weakest index, market {} token {t}: {entries} entries, {} positions owe the token",
                        m.id,
                        owing.len()
                    ));
                }
            }
        }
        faults.extend(self.audit_lend(&markets, &positions));
        // THE EXIT QUEUE: I5' for QUEUE(M), the queue's own counts, and I12 as rule 18 holds it, exactly.
        let exits = self.exits();
        for m in markets.values() {
            let gens = self.qgens(m.id);
            let rows: Vec<&ExitRow> = exits.iter().filter(|e| e.market == m.id).collect();
            let Some(q) = self.queue(m.id) else {
                if !gens.is_empty() || !rows.is_empty() {
                    faults.push(format!(
                        "market {} has no queue row and has {} generations and {} exits",
                        m.id,
                        gens.len(),
                        rows.len()
                    ));
                }
                continue;
            };
            // I5': QUEUE(M) holds the shares waiting and those retired and not yet burnt.
            let waiting: u64 = gens.iter().map(|g| g.qr).sum();
            let held = self.at(m.share_token, queue_row(EX, m.id));
            if held != waiting + q.retired {
                faults.push(format!(
                    "I5' market {}: QUEUE holds {held} shares; {waiting} wait and {} are retired",
                    m.id, q.retired
                ));
            }
            // The stored list of live generations: those with shares waiting, oldest first.
            let live: Vec<u32> = gens.iter().filter(|g| g.qr > 0).map(|g| g.g).collect();
            if live != q.live {
                faults.push(format!(
                    "market {}: the queue lists the live generations {:?}; shares wait in {live:?}",
                    m.id, q.live
                ));
            }
            if q.rows as usize != rows.len() {
                faults.push(format!(
                    "market {}: the queue counts {} exits, there are {}",
                    m.id,
                    q.rows,
                    rows.len()
                ));
            }
            // EXITDUE is the sum of what the generations' slices put aside and their rows have not been paid.
            let due = (
                gens.iter().map(|g| g.due_base).sum::<u64>(),
                gens.iter().map(|g| g.due_quote).sum::<u64>(),
            );
            if due != (q.due_base, q.due_quote) {
                faults.push(format!(
                    "market {}: EXITDUE is ({}, {}), the generations' due {due:?}",
                    m.id, q.due_base, q.due_quote
                ));
            }
            for e in &rows {
                if !gens.iter().any(|g| g.g == e.g) {
                    faults.push(format!(
                        "the exit of {} in market {} is of generation {}, which has no row",
                        e.account, m.id, e.g
                    ));
                }
            }
            for g in &gens {
                let mine: Vec<&&ExitRow> = rows.iter().filter(|e| e.g == g.g).collect();
                let stakes: u128 = mine.iter().map(|e| e.stake).sum();
                if mine.len() as u32 != g.n || stakes != g.qs || g.qs >= 1 << 112 {
                    faults.push(format!("queue generation {} of market {}: {} exits with {stakes} stake units; it counts {} with {}", g.g, m.id, mine.len(), g.n, g.qs));
                }
                // I12: due * 2^160 = the sum over its rows of (stake * (qacc - acc0) + (owed - taken) * 2^160) + qrem.
                for (t, (acc, rem, due)) in [
                    (&g.acc_base, &g.rem_base, g.due_base),
                    (&g.acc_quote, &g.rem_quote, g.due_quote),
                ]
                .into_iter()
                .enumerate()
                {
                    let (mut plus, mut minus) = (wide(rem), W::ZERO);
                    for e in &mine {
                        let (acc0, taken, owed) = if t == 0 {
                            (&e.acc0_base, e.taken_base, e.owed_base)
                        } else {
                            (&e.acc0_quote, e.taken_quote, e.owed_quote)
                        };
                        if wide(acc) < wide(acc0) {
                            faults.push(format!(
                                "I12: the exit of {} is ahead of its generation {} of market {}",
                                e.account, g.g, m.id
                            ));
                            continue;
                        }
                        plus = plus
                            .add(w(e.stake).mul(wide(acc).sub(wide(acc0))))
                            .add(w(owed).shl(160));
                        minus = minus.add(w(taken).shl(160));
                    }
                    if plus != minus.add(w(due).shl(160)) {
                        faults.push(format!("I12 market {} generation {} token {t}: {due} put aside and not paid; its rows may claim {plus} - {minus} of 2^-160", m.id, g.g));
                    }
                }
            }
        }
        faults
    }

    /// THE AUDIT OF 2e's ROWS, written apart from the service's rules
    /// (`actions-2.md` I11, I15), from the orders and the generations:
    /// - every order of kind LEND has its lend figures, and no other has;
    /// - a generation's lend row counts its orders of kind LEND (`n`), and
    ///   there is none without one; an OPEN generation's `SL` is the `sl`
    ///   of those orders and `SN` those of them under notice, `SL` no more
    ///   than its shares; a CLOSED one has neither;
    /// - THE LEND INDEX of a side is exactly the rows with `SL > 0`, by rank;
    /// - `LIN[t]` is the earning sizes, `floor((SL - SN) * R / S)`, of the
    ///   generations not beyond `earn_edge`; no snapshot is ahead of `A`;
    ///   no order's `gacc0` ahead of its generation's `gacc` settled at
    ///   `A`; no order has taken more than it earned; what the orders may
    ///   still claim is no more than `OWED`;
    /// - I15: a position counts its owner's lendable orders of the market
    ///   (`sl > 0`), and nobody both owes and lends in a market.
    fn audit_lend(
        &self,
        markets: &BTreeMap<u32, MarketRow>,
        positions: &[PositionRow],
    ) -> Vec<String> {
        let mut faults = Vec::new();
        let orders: BTreeMap<u64, OrderRow> =
            self.orders().into_iter().map(|o| (o.id, o)).collect();
        let lend_orders: BTreeMap<u64, LendOrderRow> =
            self.lend_orders().into_iter().map(|l| (l.id, l)).collect();
        let gens: BTreeMap<(u32, u8, u32, u32), GenRow> = self
            .gens()
            .into_iter()
            .map(|g| ((g.market, g.side, g.rank, g.g), g))
            .collect();
        let rows = self.lend_gens();
        for o in orders.values() {
            if (o.kind == 2) != lend_orders.contains_key(&o.id) {
                faults.push(format!(
                    "order {} is of kind {} and has {} lend figures",
                    o.id,
                    o.kind,
                    if o.kind == 2 { "no" } else { "its own" }
                ));
            }
        }
        for id in lend_orders.keys().filter(|id| !orders.contains_key(id)) {
            faults.push(format!(
                "the lend figures of order {id} have no order of kind LEND"
            ));
        }
        // The lend orders of a generation, with their figures.
        let of = |key: (u32, u8, u32, u32)| -> Vec<&LendOrderRow> {
            orders
                .values()
                .filter(|o| (o.market, o.side, o.rank, o.g) == key)
                .filter_map(|o| lend_orders.get(&o.id))
                .collect()
        };
        for o in orders.values().filter(|o| o.kind == 2) {
            let key = (o.market, o.side, o.rank, o.g);
            if !rows.iter().any(|l| (l.market, l.side, l.rank, l.g) == key) {
                faults.push(format!(
                    "I11: the lend order {} rests in the generation {key:?}, which has no lend figures",
                    o.id
                ));
            }
        }
        for m in markets.values() {
            let debts = self.debts(m.id);
            for t in 0..2usize {
                let side = if t == 1 { math::BID } else { math::ASK };
                let d = &debts[t];
                let (mut lin, mut unclaimed) = (0u128, 0u128);
                let mine: Vec<&LendGenRow> = rows
                    .iter()
                    .filter(|l| l.market == m.id && l.side == side)
                    .collect();
                // The index against a walk over every row.
                let walked: Vec<(u32, u32)> = mine
                    .iter()
                    .filter(|l| l.sl > 0)
                    .map(|l| (l.rank, l.g))
                    .collect();
                let indexed: Vec<(u32, u32)> = self
                    .lend_index(m.id, side)
                    .iter()
                    .map(|l| (l.rank, l.g))
                    .collect();
                if walked != indexed {
                    faults.push(format!(
                        "the lend index, market {} side {side}: it has {indexed:?}; the rows with SL > 0 are {walked:?}",
                        m.id
                    ));
                }
                for l in mine {
                    let key = (l.market, l.side, l.rank, l.g);
                    let at = format!("I11: market {} level {key:?}", m.id);
                    let its = of(key);
                    if its.is_empty() || its.len() != l.n as usize {
                        faults.push(format!(
                            "{at}: lend figures that count {} orders of kind LEND; {} rest in it",
                            l.n,
                            its.len()
                        ));
                    }
                    let gen = gens.get(&key).filter(|g| g.open);
                    let (mut size, mut free) = (0u128, 0u128);
                    match gen {
                        Some(g) => {
                            let sl: u128 = its.iter().map(|lo| lo.sl).sum();
                            let sn: u128 = its
                                .iter()
                                .filter(|lo| lo.notice_ends != 0)
                                .map(|lo| lo.sl)
                                .sum();
                            if (sl, sn) != (l.sl, l.sn) || l.sl > g.s {
                                faults.push(format!(
                                    "{at}: SL {} SN {}, its orders say {sl}, {sn}; the generation has {} shares",
                                    l.sl, l.sn, g.s
                                ));
                                continue;
                            }
                            free = sl - sn;
                            if free > 0 {
                                size = w(free).mul(w(g.r)).div_floor(w(g.s)).to_u128().unwrap();
                            }
                        }
                        None if (l.sl, l.sn) != (0, 0) => {
                            faults.push(format!(
                                "{at}: closed, and still in the lend index (SL {})",
                                l.sl
                            ));
                            continue;
                        }
                        None => {}
                    }
                    let earns = d.earn_edge != 0
                        && if t == 1 {
                            l.rank >= d.earn_edge
                        } else {
                            l.rank <= d.earn_edge
                        };
                    if earns {
                        lin += size;
                    }
                    if l.snap_a > d.a {
                        faults.push(format!(
                            "{at}: its snapshot {} is ahead of A {}",
                            l.snap_a, d.a
                        ));
                        continue;
                    }
                    // What its orders may claim once it is settled at `A` as it stands.
                    let mut gacc = l.gacc;
                    if earns && free > 0 {
                        gacc += w(d.a - l.snap_a)
                            .mul(w(size))
                            .div_floor(w(free))
                            .to_u128()
                            .unwrap();
                    }
                    for lo in its {
                        if lo.gacc0 > gacc {
                            faults.push(format!(
                                "{at}: order {} has gacc0 {} ahead of its generation's {gacc}",
                                lo.id, lo.gacc0
                            ));
                            continue;
                        }
                        // (Under a notice it has what `giveNotice` fixed.)
                        let accrued = if lo.notice_ends == 0 {
                            w(lo.sl).mul(w(gacc - lo.gacc0)).shr(64).to_u128().unwrap()
                        } else {
                            0
                        };
                        let earned = lo.ifix as u128 + accrued;
                        if earned < lo.itaken as u128 {
                            faults.push(format!(
                                "{at}: order {} has taken {} of interest and earned {earned}",
                                lo.id, lo.itaken
                            ));
                            continue;
                        }
                        unclaimed += earned - lo.itaken as u128;
                    }
                }
                if lin != d.lin as u128 {
                    faults.push(format!(
                        "I11: market {} token {t}: LIN is {}, the earning levels hold {lin}",
                        m.id, d.lin
                    ));
                }
                if unclaimed > d.owed as u128 {
                    faults.push(format!(
                        "I11: market {} token {t}: the lend orders may claim {unclaimed} of interest, OWED is {}",
                        m.id, d.owed
                    ));
                }
            }
        }
        // I15, from the orders: who lends in which market.
        let mut lends: BTreeMap<(AccountNumber, u32), u32> = BTreeMap::new();
        for o in orders.values() {
            if lend_orders.get(&o.id).is_some_and(|lo| lo.sl > 0) {
                *lends.entry((o.owner, o.market)).or_default() += 1;
            }
        }
        for p in positions {
            let counted = lends.remove(&(p.account, p.market)).unwrap_or(0);
            if counted != p.lend_orders as u32 {
                faults.push(format!(
                    "I15: {} has {counted} lendable orders in market {}, counted {}",
                    p.account, p.market, p.lend_orders
                ));
            }
            if (p.ds_base, p.ds_quote) != (0, 0) && p.lend_orders > 0 {
                faults.push(format!(
                    "I15: {} both owes and lends in market {}",
                    p.account, p.market
                ));
            }
        }
        for ((account, market), n) in lends {
            faults.push(format!(
                "I15: {account} has {n} lendable orders in market {market} and no position row"
            ));
        }
        faults
    }

    /// Everything a refused action, and a read, must leave as it was:
    /// `ex`'s rows, stage 2's with them (the parts, each market's
    /// parameters, clock and exit queue, every position and exit), and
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
            out += &format!(
                "{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n",
                self.params(m.id),
                self.clock(m.id),
                self.queue(m.id),
                self.qgens(m.id),
                self.debts(m.id)
            );
        }
        out += &format!(
            "{:?}\n{:?}\n{:?}\n",
            self.config2(),
            self.positions(),
            self.exits()
        );
        out += &format!("{:?}\n{:?}\n", self.lend_gens(), self.lend_orders());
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
            // What the exit queue has put aside for leavers (EXITDUE) and retired; no queue: nothing.
            let (due, retired) = self
                .queue(m.id)
                .map_or(((0, 0), 0), |q| ((q.due_base, q.due_quote), q.retired));
            // I1' (replaces I1): the pool's rows are reserve plus pot plus what leavers may still claim, less what is lent.
            let (has_base, has_quote) = (
                self.at(m.base, pool_row(EX, m.id)),
                self.at(m.quote, pool_row(EX, m.id)),
            );
            // What is lent is not in the row; the lenders' interest not yet taken is, and so is what the
            // pool owes accounts on their position rows:
            // `R + F - SD + OWED + EXITDUE + DUE` (the service books no loss: no LOST).
            let debts = self.debts(m.id);
            let (lent, owed, owes) = (
                debts.clone().map(|d| d.sd),
                debts.clone().map(|d| d.owed),
                debts.map(|d| d.due),
            );
            let says = (
                p.x as u128 + p.fx as u128 + due.0 as u128 + owed[0] as u128 + owes[0] as u128,
                p.y as u128 + p.fy as u128 + due.1 as u128 + owed[1] as u128 + owes[1] as u128,
            );
            if (
                has_base as u128 + lent[0] as u128,
                has_quote as u128 + lent[1] as u128,
            ) != says
            {
                faults.push(format!(
                    "I1' market {}: POOL holds ({has_base}, {has_quote}) and has lent {lent:?}; the figures say {says:?} (of them OWED to lenders {owed:?}, DUE to accounts {owes:?})",
                    m.id
                ));
            }
            // I3: PAID holds what is unclaimed, which is the sum of `due`.
            let paid = (
                self.at(m.base, paid_row(EX, m.id)),
                self.at(m.quote, paid_row(EX, m.id)),
            );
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
            // I5' (replaces I5): the share token's supply is T and the shares retired and not yet burnt. I4: ISSUER holds nothing.
            let share = self.token_row(m.share_token);
            if share.issued - share.retired != p.t + retired {
                faults.push(format!(
                    "I5' market {}: supply {}, T {} and {retired} retired",
                    m.id,
                    share.issued - share.retired,
                    p.t
                ));
            }
            let own = self.wallet(EX, m.share_token);
            if own != 0 {
                faults.push(format!("I4 market {}: ISSUER holds {own} shares", m.id));
            }
            // I6: the pool's floors.
            if p.x < math::minx(m.bp) || p.y < math::MINY {
                faults.push(format!(
                    "I6 market {}: reserves ({}, {}) under the floor",
                    m.id, p.x, p.y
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
