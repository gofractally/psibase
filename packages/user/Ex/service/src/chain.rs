//! `rules::World` on the chain: `ex`'s own tables, the token service
//! asked as `ex`, and the UI events.
//!
//! WHAT IS CALLED ON THE TOKEN SERVICE (`tokens-contract.md` B, C):
//! `transfer` (every leg; flags 0, the destination row's terms),
//! `accept` (once per token), `setOrder` on then off (opens a spot row
//! empty), `createWith`, `mint`, `burn` (a market's share token),
//! `getEscrow` (a row whose trustee is `ex`), `getToken`.

use crate::rules::{Event, Leg, Look, TokenInfo, World, R};
use crate::tables::*;
use crate::ui;
use event_wire::{Audience, Kind};
use psibase::services::token_types::{Precision, Quantity};
use psibase::services::tokens::{
    Address, Orders, Proxies, Terms, TokenSettings, TransferFlags, Wrapper as Tokens,
};
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, Memo, ServiceWrapper, Table};
use psio::pjson::Value;

pub struct OnChain {
    ex: AccountNumber,
    sender: AccountNumber,
}

impl OnChain {
    pub fn new() -> OnChain {
        OnChain {
            ex: psibase::get_service(),
            sender: psibase::get_sender(),
        }
    }
}

impl Default for OnChain {
    fn default() -> Self {
        Self::new()
    }
}

/// What a row of the token service holds (`getEscrow`, which answers the
/// trustee and its own services): what an action of `ex` sees, and what a
/// read of `ex+1` sees that runs an action's rules on a copy.
pub fn look(token: u32, at: &Address) -> Look {
    let row = Tokens::call().getEscrow(token, *at);
    Look {
        amount: row.amount.value,
        exists: row.exists,
        frozen: row.orders.0 & Orders::FROZEN.0 != 0,
    }
}

/// The settings a listable token has (C3), and a share token is made with (B5).
pub const LISTABLE: TokenSettings = TokenSettings(
    TokenSettings::UNRECALLABLE.0 | TokenSettings::UNFREEZABLE.0 | TokenSettings::UNCANCELLABLE.0,
);

/// The listing rule: the issuer can neither recall, freeze nor cancel,
/// and neither transfers nor acceptance can ever be routed to it.
pub fn listable(flags: TokenSettings, may_proxy: Proxies) -> bool {
    flags.0 & LISTABLE.0 == LISTABLE.0
        && may_proxy.0 & (Proxies::TRANSFER.0 | Proxies::ACCEPT.0) == 0
}

/// A leg's `data`: one pjson object (`tokens-contract.md` M), packed by
/// the tree's coder.
pub fn pack_leg(leg: &Leg) -> Vec<u8> {
    let mut members: Vec<(&[u8], Value)> = vec![
        (b"v", Value::UInt(1)),
        (b"w", Value::Str(leg.w.as_bytes(), 0)),
        (b"mk", Value::UInt(leg.mk as u128)),
    ];
    if let Some(s) = leg.s {
        members.push((b"s", Value::UInt(s as u128)));
    }
    if let Some(p) = leg.p {
        members.push((b"m", Value::UInt(p.m as u128)));
        members.push((
            b"x",
            if p.x < 0 {
                Value::NegInt((-(p.x as i32)) as u128)
            } else {
                Value::UInt(p.x as u128)
            },
        ));
    }
    if let Some(o) = leg.o {
        members.push((b"o", Value::UInt(o as u128)));
    }
    if let Some((b, q)) = leg.bq {
        members.push((b"b", Value::UInt(b as u128)));
        members.push((b"q", Value::UInt(q as u128)));
    }
    if let Some(f) = leg.f {
        members.push((b"f", Value::UInt(f as u128)));
    }
    if let Some(t) = leg.t {
        members.push((b"t", Value::UInt(t as u128)));
    }
    let mut out = Vec::new();
    psio::pjson::encode(&Value::Object(members), &mut out);
    out
}

fn stream(audience: &Audience, index: u8, data: &[u8]) {
    let packed = event_wire::pack(audience, index, data);
    unsafe { psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32) }
}

fn memo(text: &str) -> Memo {
    Memo::new(text.to_string()).unwrap()
}

impl World for OnChain {
    fn ex(&self) -> AccountNumber {
        self.ex
    }
    fn sender(&self) -> AccountNumber {
        self.sender
    }
    fn share_of(&mut self, token: u32) -> u32 {
        TokenTable::new()
            .get_index_pk()
            .get(&token)
            .map_or(0, |t| t.share_of)
    }
    fn seq(&mut self) -> u64 {
        let act = Transact::pack_from(self.ex).currentBlock();
        let header = psibase::call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let block = psio::PsszView::<psibase::BlockHeader>::trusted(&header).blockNum();
        let block = u32::from_le_bytes(block.bytes()[..4].try_into().unwrap());
        let n = SeqTable::new()
            .get_index_pk()
            .get(&())
            .filter(|s| s.block == block)
            .map_or(0, |s| s.next);
        (block as u64) << 32 | n as u64
    }
    fn put_seq(&mut self, next: u64) {
        let row = SeqRow {
            block: (next >> 32) as u32,
            next: next as u32,
        };
        SeqTable::new().put(&row).unwrap();
    }
    fn config2(&mut self) -> Config2Row {
        Config2Table::new()
            .get_index_pk()
            .get(&())
            .unwrap_or_else(crate::two::config2_default)
    }
    fn put_config2(&mut self, c: &Config2Row) {
        Config2Table::new().put(c).unwrap();
    }
    fn params(&mut self, market: u32) -> Option<crate::MarginParams> {
        ParamsTable::new()
            .get_index_pk()
            .get(&market)
            .map(|r| r.params)
    }
    fn put_params(&mut self, market: u32, p: &crate::MarginParams) {
        ParamsTable::new()
            .put(&ParamsRow { market, params: *p })
            .unwrap();
    }
    fn clock(&mut self, market: u32) -> Option<ClockRow> {
        ClockTable::new().get_index_pk().get(&market)
    }
    fn put_clock(&mut self, c: &ClockRow) {
        ClockTable::new().put(c).unwrap();
    }
    fn surcharge(&mut self, market: u32) -> Option<SurchargeRow> {
        SurchargeTable::new().get_index_pk().get(&market)
    }
    fn put_surcharge(&mut self, s: &SurchargeRow) {
        SurchargeTable::new().put(s).unwrap();
    }
    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        PositionTable::new().get_index_pk().get(&(account, market))
    }
    fn put_position(&mut self, p: &PositionRow) {
        PositionTable::new().put(p).unwrap();
    }
    fn del_position(&mut self, p: &PositionRow) {
        PositionTable::new().remove(p);
    }
    fn step(&mut self, market: u32, token: u32, step: i32) -> Option<StepRow> {
        let key = crate::margin::step_key(step);
        StepTable::new().get_index_pk().get(&(market, token, key))
    }
    fn put_step(&mut self, s: &StepRow) {
        StepTable::new().put(s).unwrap();
    }
    fn del_step(&mut self, s: &StepRow) {
        StepTable::new().remove(s);
    }
    fn step_from(&mut self, market: u32, token: u32, rung: u32) -> Option<StepRow> {
        StepTable::new()
            .get_index_pk()
            .range((market, token, rung)..=(market, token, u32::MAX))
            .next()
    }
    fn closed(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        let key = (market, token, rung, round);
        ClosedTable::new().get_index_pk().get(&key)
    }
    fn put_closed(&mut self, c: &ClosedRow) {
        ClosedTable::new().put(c).unwrap();
    }
    fn del_closed(&mut self, c: &ClosedRow) {
        ClosedTable::new().remove(c);
    }
    fn closed_from(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        ClosedTable::new()
            .get_index_pk()
            .range((market, token, rung, round)..=(market, u32::MAX, u32::MAX, u32::MAX))
            .next()
    }
    fn closed_back(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        ClosedTable::new()
            .get_index_pk()
            .range((market, token, rung, 0)..=(market, token, rung, round))
            .next_back()
    }
    fn chase(&mut self, market: u32, token: u32) -> Option<ChaseRow> {
        ChaseTable::new().get_index_pk().get(&(market, token))
    }
    fn put_chase(&mut self, c: &ChaseRow) {
        ChaseTable::new().put(c).unwrap();
    }
    fn owed(&mut self, market: u32, token: u32) -> Option<OwedRow> {
        OwedTable::new().get_index_pk().get(&(market, token))
    }
    fn put_owed(&mut self, o: &OwedRow) {
        OwedTable::new().put(o).unwrap();
    }
    fn del_owed(&mut self, o: &OwedRow) {
        OwedTable::new().remove(o);
    }
    fn member_from(
        &mut self,
        group: (u32, u32, i32, u32),
        seen: u32,
        account: AccountNumber,
    ) -> Option<PositionRow> {
        let (market, token, step, round) = group;
        let last = AccountNumber::new(u64::MAX);
        PositionTable::new()
            .get_index::<(u32, u32, i32, u32, u32, AccountNumber)>(1)
            .range(
                (market, token, step, round, seen, account)
                    ..=(market, token, step, round, u32::MAX, last),
            )
            .next()
    }
    fn debt(&mut self, market: u32, token: u32) -> Option<DebtRow> {
        DebtTable::new().get_index_pk().get(&(market, token))
    }
    fn put_debt(&mut self, d: &DebtRow) {
        DebtTable::new().put(d).unwrap();
    }
    fn now(&self) -> u32 {
        // The block's header as `transact` gives it, of which one field
        // is read where it lies (as the token service does).
        let act = Transact::pack_from(self.ex).currentBlock();
        let header = psibase::call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<psibase::BlockHeader>::trusted(&header).time();
        u32::from_le_bytes(time.bytes()[..4].try_into().unwrap())
    }

    fn config(&mut self) -> ConfigRow {
        ConfigTable::new()
            .get_index_pk()
            .get(&())
            .unwrap_or(ConfigRow {
                next_market: 1,
                next_order: 1,
                max_levels: crate::math::DEFAULT_MAX_LEVELS,
                min_take: crate::math::DEFAULT_MIN_TAKE,
            })
    }
    fn put_config(&mut self, c: &ConfigRow) {
        ConfigTable::new().put(c).unwrap();
    }
    fn market(&mut self, id: u32) -> Option<MarketRow> {
        MarketTable::new().get_index_pk().get(&id)
    }
    fn put_market(&mut self, m: &MarketRow) {
        MarketTable::new().put(m).unwrap();
    }
    fn market_of_pair(&mut self, lo: u32, hi: u32, fee_ppm: u32) -> bool {
        MarketTable::new()
            .get_index::<(u32, u32, u32)>(1)
            .get(&(lo, hi, fee_ppm))
            .is_some()
    }
    fn pool(&mut self, id: u32) -> Option<PoolRow> {
        PoolTable::new().get_index_pk().get(&id)
    }
    fn put_pool(&mut self, p: &PoolRow) {
        PoolTable::new().put(p).unwrap();
    }
    fn accepted(&mut self, token: u32) -> bool {
        TokenTable::new().get_index_pk().get(&token).is_some()
    }
    fn set_accepted(&mut self, token: u32, share_of: u32) {
        TokenTable::new()
            .put(&TokenRow { token, share_of })
            .unwrap();
    }

    fn head(&mut self, market: u32, side: u8, rank: u32) -> Option<LevelRow> {
        LevelTable::new().get_index_pk().get(&(market, side, rank))
    }
    fn put_head(&mut self, h: &LevelRow) {
        LevelTable::new().put(h).unwrap();
    }
    fn del_head(&mut self, market: u32, side: u8, rank: u32) {
        let table = LevelTable::new();
        if let Some(h) = table.get_index_pk().get(&(market, side, rank)) {
            table.remove(&h);
        }
    }
    fn gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<GenRow> {
        GenTable::new().get_index_pk().get(&(market, side, rank, g))
    }
    fn put_gen(&mut self, g: &GenRow) {
        GenTable::new().put(g).unwrap();
    }
    fn del_gen(&mut self, g: &GenRow) {
        GenTable::new().remove(g);
    }
    fn book_add(&mut self, market: u32, side: u8, rank: u32) {
        BookTable::new()
            .put(&BookRow { market, side, rank })
            .unwrap();
    }
    fn book_del(&mut self, market: u32, side: u8, rank: u32) {
        BookTable::new().remove(&BookRow { market, side, rank });
    }
    fn best_from(&mut self, market: u32, side: u8, rank: u32) -> Option<u32> {
        let table = BookTable::new();
        let index = table.get_index_pk();
        let row = if side == crate::math::BID {
            index
                .range((market, side, 0)..=(market, side, rank))
                .next_back()
        } else {
            index
                .range((market, side, rank)..=(market, side, u32::MAX))
                .next()
        };
        row.map(|r| r.rank)
    }

    fn order(&mut self, id: u64) -> Option<OrderRow> {
        OrderTable::new().get_index_pk().get(&id)
    }
    fn put_order(&mut self, o: &OrderRow) {
        OrderTable::new().put(o).unwrap();
    }
    fn del_order(&mut self, o: &OrderRow) {
        OrderTable::new().remove(o);
    }
    fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow> {
        OrderTable::new()
            .get_index::<(AccountNumber, u32, u64)>(1)
            .range((owner, market, 0)..=(owner, market, u64::MAX))
            .take(limit)
            .collect()
    }

    fn token(&mut self, id: u32) -> Option<TokenInfo> {
        Tokens::call().getToken(id).map(|t| TokenInfo {
            precision: t.precision,
            listable: listable(t.flags, t.may_proxy),
        })
    }
    fn accept(&mut self, token: u32) {
        Tokens::call().accept(token);
    }
    fn look(&mut self, token: u32, at: &Address) -> Look {
        look(token, at)
    }
    fn transfer(
        &mut self,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        terms: u8,
        leg: &Leg,
    ) -> R<()> {
        // The token service makes it or stops the whole action.
        Tokens::call().transfer(
            token,
            *from,
            *to,
            Quantity::from(amount),
            memo(leg.memo()),
            pack_leg(leg),
            TransferFlags(0),
            Terms(terms),
        );
        Ok(())
    }
    fn open_row(&mut self, token: u32, at: &Address, terms: u8) {
        // B3: a trustee opens a row empty by setting its order on, which
        // it then takes off again.
        Tokens::call().setOrder(token, *at, true, Some(Terms(terms)));
        Tokens::call().setOrder(token, *at, false, None);
    }
    fn new_share_token(&mut self, precision: u8) -> u32 {
        let precision = match Precision::new(precision) {
            Ok(p) => p,
            Err(_) => psibase::abort_message("overflow"),
        };
        Tokens::call().createWith(precision, Quantity::from(u64::MAX), LISTABLE, Proxies(0))
    }
    fn mint(&mut self, token: u32, amount: u64) {
        Tokens::call().mint(token, Quantity::from(amount), memo("Pool shares"));
    }
    fn burn(&mut self, token: u32, amount: u64) {
        Tokens::call().burn(token, Quantity::from(amount), memo("Pool shares"));
    }

    fn index(&mut self, r: crate::index::Record) {
        psibase::index_event(
            // A record handed for the sender's line alone has its own
            // limit, and so has a cover's row for the tape.
            match r.kind {
                crate::index::PAID => crate::index::GAS_PAID,
                crate::index::COVER => crate::index::GAS_COVER,
                _ => crate::index::GAS,
            },
            crate::index::THREAD,
            crate::index::SERVICE,
            &[],
            &psio::to_pssz(&r),
        );
    }

    fn emit(&mut self, e: Event) {
        match e {
            Event::MarketCreated(m, side_pool) => {
                let e = ui::MarketCreated {
                    market: m.id,
                    base: m.base,
                    quote: m.quote,
                    feePpm: m.fee_ppm,
                    shareToken: m.share_token,
                    basePrecision: m.bp,
                    sidePoolOf: side_pool,
                    quotePrecision: m.qp,
                    baseName: m.base_name,
                    quoteName: m.quote_name,
                };
                stream(&Audience::Public, ui::MARKET_CREATED, &psio::to_pssz(&e));
            }
            Event::PoolChanged(p, time) => {
                let e = ui::PoolChanged {
                    market: p.id,
                    base: p.x,
                    quote: p.y,
                    shares: p.t,
                    feeBase: p.fx,
                    feeQuote: p.fy,
                    time,
                };
                stream(&Audience::Public, ui::POOL_CHANGED, &psio::to_pssz(&e));
            }
            Event::LevelChanged(g) => {
                let p = crate::math::Price::from_rank(g.rank);
                let e = ui::LevelChanged {
                    market: g.market,
                    side: g.side,
                    m: p.m,
                    x: p.x,
                    generation: g.g,
                    remaining: if g.open { g.r } else { g.r0 },
                    shares: g.s,
                    acc: g.acc,
                    open: g.open,
                    due: g.due,
                    n: g.n,
                };
                stream(&Audience::Public, ui::LEVEL_CHANGED, &psio::to_pssz(&e));
            }
            Event::ConfigChanged(max_levels, min_take) => {
                stream(
                    &Audience::Public,
                    ui::CONFIG_CHANGED,
                    &psio::to_pssz(&ui::ConfigChanged {
                        maxLevels: max_levels,
                        minTake: min_take,
                    }),
                );
            }
            Event::ClockChanged(c) => {
                let e = ui::ClockChanged {
                    market: c.market,
                    slow: c.slow,
                    time: c.time,
                    variance: c.variance,
                    sample: c.sample,
                    sum: c.sum,
                };
                stream(&Audience::Public, ui::CLOCK_CHANGED, &psio::to_pssz(&e));
            }
            Event::SurchargeChanged(s) => {
                let e = ui::SurchargeChanged {
                    market: s.market,
                    base: s.base,
                    quote: s.quote,
                };
                stream(&Audience::Public, ui::SURCHARGE_CHANGED, &psio::to_pssz(&e));
            }
            Event::ParamsChanged(market, params) => {
                let e = ui::ParamsChanged { market, params };
                stream(&Audience::Public, ui::PARAMS_CHANGED, &psio::to_pssz(&e));
            }
            Event::OpenChanged(open, built) => {
                let e = ui::OpenChanged { open, built };
                stream(&Audience::Public, ui::OPEN_CHANGED, &psio::to_pssz(&e));
            }
            Event::ChaseChanged(c) => {
                let e = ui::ChaseChanged {
                    market: c.market,
                    token: c.token,
                    top: c.top,
                    low: c.low,
                    since: c.since,
                };
                stream(&Audience::Public, ui::CHASE_CHANGED, &psio::to_pssz(&e));
            }
            Event::CoverMade {
                market,
                token,
                cause,
                time,
                bought,
                sold,
                fee,
                charge,
                from_pool,
                crossed,
                part_ppm,
                accounts,
                seq,
            } => {
                let e = ui::CoverMade {
                    market,
                    token,
                    cause,
                    time,
                    bought,
                    sold,
                    fee,
                    charge,
                    fromPool: from_pool,
                    crossed,
                    partPpm: part_ppm,
                    accounts,
                    seq,
                };
                stream(&Audience::Public, ui::COVER_MADE, &psio::to_pssz(&e));
            }
            Event::Covered {
                account,
                market,
                token,
                sold,
                repaid,
                charge,
                covers,
                time,
                seq,
            } => {
                let e = ui::Covered {
                    account,
                    market,
                    token,
                    sold,
                    repaid,
                    charge,
                    covers,
                    time,
                    seq,
                };
                stream(
                    &Audience::of(&[account.value]),
                    ui::COVERED,
                    &psio::to_pssz(&e),
                );
            }
            Event::PositionChanged {
                account,
                market,
                held,
                pos,
                ratio,
            } => {
                let e = ui::PositionChanged {
                    account,
                    market,
                    heldBase: held[0],
                    heldQuote: held[1],
                    token: pos.as_ref().map_or(0, |p| p.token),
                    units: pos.as_ref().map_or(0, |p| p.units),
                    step: pos.as_ref().map_or(0, |p| p.step),
                    principal: pos.as_ref().map_or(0, |p| p.principal),
                    cost: pos.as_ref().map_or(0, |p| p.cost),
                    ratio,
                };
                stream(
                    &Audience::of(&[account.value]),
                    ui::POSITION_CHANGED,
                    &psio::to_pssz(&e),
                );
            }
            Event::DebtChanged(d) => {
                let e = ui::DebtChanged {
                    market: d.market,
                    token: d.token,
                    sd: d.sd,
                    shares: d.shares,
                    rate: d.rate,
                    rateTime: d.rate_time,
                    time: d.time,
                    earned: d.earned,
                    residual: d.residual,
                    steps: d.steps,
                };
                stream(&Audience::Public, ui::DEBT_CHANGED, &psio::to_pssz(&e));
            }
            Event::Traded {
                market,
                side,
                base,
                quote,
                fee,
                pool_base,
                levels,
                px,
                time,
                seq,
            } => {
                let e = ui::Traded {
                    market,
                    side,
                    base,
                    quote,
                    fee,
                    poolBase: pool_base,
                    levels,
                    px,
                    time,
                    seq,
                };
                stream(&Audience::Public, ui::TRADED, &psio::to_pssz(&e));
            }
            Event::OrderUnpaid {
                account,
                order,
                market,
                unpaid,
            } => {
                let e = ui::OrderUnpaid {
                    account,
                    order,
                    market,
                    unpaid,
                };
                stream(
                    &Audience::of(&[account.value]),
                    ui::ORDER_UNPAID,
                    &psio::to_pssz(&e),
                );
            }
            Event::OrderChanged(o, open) => {
                let p = crate::math::Price::from_rank(o.rank);
                let e = ui::OrderChanged {
                    account: o.owner,
                    order: o.id,
                    market: o.market,
                    side: o.side,
                    m: p.m,
                    x: p.x,
                    generation: o.g,
                    s: o.s,
                    acc0: o.acc0,
                    kind: o.kind,
                    open,
                };
                stream(
                    &Audience::of(&[o.owner.value]),
                    ui::ORDER_CHANGED,
                    &psio::to_pssz(&e),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The listing rule (C3), both halves. The token service makes no
    /// token that may proxy and has the three settings, so the half that
    /// reads `may_proxy` is reached by no token of a chain: only here.
    #[test]
    fn the_listing_rule() {
        assert!(listable(TokenSettings(7), Proxies(0)));
        assert!(listable(
            TokenSettings(7 | 16),
            Proxies(Proxies::SET_UP.0 | Proxies::READ.0)
        ));
        for missing in [6, 5, 3, 0] {
            assert!(
                !listable(TokenSettings(missing), Proxies(0)),
                "settings {missing}"
            );
        }
        assert!(!listable(TokenSettings(7), Proxies::TRANSFER));
        assert!(!listable(TokenSettings(7), Proxies::ACCEPT));
    }
}
