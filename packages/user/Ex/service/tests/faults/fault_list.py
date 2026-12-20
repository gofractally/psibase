"""THE PLANTED FAULTS of the Ex service, stage 2 (sub-stages 2a to 2f, and rule 4c under stage 2): the data of
faults.py.

A fault is (id, what it is, [(file under packages/user/Ex, the text that is there, the text planted)], the
filter of tests/run.sh that must go red).

THE TEXT THAT IS THERE IS THERE EXACTLY ONCE: whole lines of the source as the tree's rustfmt leaves it, with
as many lines around the change as make them the only such lines of the file. faults.py looks at the whole
list before it plants anything and fails the run for a text that is not there, or is there twice
(`faults.py --check` does only that). A fault that changes two places is two edits, each found once.

A fault belongs here when a test must fail from it WITHOUT a change of the interface.
"""

# The files.
R, TW, QU = 'service/src/rules.rs', 'service/src/rules/two.rs', 'service/src/rules/queue.rs'
M, P = 'service/src/math.rs', 'service/src/params.rs'
C, L = 'service/src/chain.rs', 'service/src/lib.rs'
Q, PL = 'query-service/src/lib.rs', 'client-plugin/src/wire.rs'
D, FG = 'service/src/rules/debt.rs', 'service/src/debt.rs'
LN, TR = 'service/src/rules/lend.rs', 'service/src/rules/trial.rs'
# The rig (a fault of the rig is planted like one of the service: its test must go red).
PE, RIG = 'tests/src/people.rs', 'tests/src/join/rig.rs'

# ---- SUB-STAGES 2a AND 2b (the margin account, the wall, the clock, the band, rules 20 and 21, the upgrade).
FAULTS_2AB = [
 # ---- the wall (vectors-2.md: "a spot take paid from MARGIN"; the cover step's is 2d)
 ('W1', 'wall: a spot action pays from the margin row', [(R, '    fn debit(&mut self, token: u32, to: &Address, amount: u64, terms: u8, leg: &Leg) -> R<()> {\n        if self.margin {\n', '    fn debit(&mut self, token: u32, to: &Address, amount: u64, terms: u8, leg: &Leg) -> R<()> {\n        if true {\n')], 'stage2_band_level_beyond'),
 ('W2', 'wall, m-take: a margin take\'s delivery is paid into SPOT', [(R, '    fn deliver(&mut self, token: u32, from: &Address, amount: u64, leg: &Leg) {\n        if self.margin {\n', '    fn deliver(&mut self, token: u32, from: &Address, amount: u64, leg: &Leg) {\n        if false {\n')], 'stage2_m_take_from_margin'),
 ('W3', 'S2: the guard removed', [(R, ') -> R<()> {\n    if w.sender() != owner && covered != Some(owner) {\n        return Err("fault: margin");\n', ') -> R<()> {\n    if false {\n        return Err("fault: margin");\n')], 'a_margin_row_is_debited'),
 ('W4', "S2 on chain: a margin take pays from ANOTHER account's margin row (stopped by S2's function)", [(R, '            debit_margin(\n                self.w,\n                self.sender,\n                self.m.id,\n                token,\n                to,\n                amount,\n                terms,\n                leg,\n                None,\n            )\n', '            debit_margin(\n                self.w, self.ex, self.m.id, token, to, amount, terms, leg, None,\n            )\n')], 'stage2_m_take_from_margin'),
 # ---- m-open ("opening on 0x21 or 0x23")
 ('O1', 'm-open: the margin row opened on 0x23', [(TW, '        w.open_row(token, &at, TERMS_MARGIN);\n', '        w.open_row(token, &at, TERMS_SPOT);\n')], 'stage2_m_open_terms'),
 ('O2', 'm-open: the margin row opened on 0x21', [(TW, '        w.open_row(token, &at, TERMS_MARGIN);\n', '        w.open_row(token, &at, TERMS_POOL);\n')], 'stage2_m_open_terms'),
 ('O3', 'openMargin steps the market\'s clock', [(TW, '    margin_token(w.config2().open, &m, token)?;\n', '    margin_token(w.config2().open, &m, token)?;\n    Act::new(w, market)?.done()?;\n')], 'stage2_m_open_terms'),
 # ---- m-credit ("held raised by the amount named instead of by reading the row")
 ('CR1', 'm-credit: held is never raised by reading the row (only by the amounts actions name)', [(D, '            p.held[t] = p.held[t].max(self.w.look(token, &row).amount);\n', '            let _ = (token, &row);\n')], 'stage2_m_credit'),
 ('CR2', 'credit says no positionChanged when nothing changed', [(TW, '    act.said = true;\n', '')], 'stage2_m_credit'),
 ('CR3', 'credit runs no clock step', [(TW, 'pub fn credit<W: World>(w: &mut W, market: u32) -> R<()> {\n    let mut act = Act::new(w, market)?;\n', 'pub fn credit<W: World>(w: &mut W, market: u32) -> R<()> {\n    let mut act = Act::quiet(w, market)?;\n    act.open = act.w.config2().open;\n')], 'stage2_m_credit'),
 # ---- m-take
 ('T1', '9m: with BORROW closed, a margin take that needs more than is held borrows', [(R, '                if self.open & part::BORROW == 0 {\n                    return Err(BORROWING);\n                }\n', '')], 'stage2_m_take_refusals'),
 ('T2', '9m: held is not changed by the take', [(R, '            repaid = self.m2(self.sender, &mut p, true)?;\n            self.put_pos(self.sender, p);\n', '            repaid = self.m2(self.sender, &mut p, true)?;\n')], 'stage2_m_take_from_margin'),
 ('T4', '6m: a margin order is not answered `margin cannot rest`', [(R, '    if o.mode != 0 && act.open & part::MARGIN != 0 {\n', '    if false {\n')], 'stage2_m_take_refusals'),
 ('T5', 'a take in margin mode while MARGIN is closed is made as a spot take', [(R, '    if mode != 0 {\n', '    if false {\n')], 'stage2_open_bits_closed_texts'),
 # ---- the moves (rule 12)
 ('MV1', 'toSpot, withdrawMargin: held not lowered', [(TW, '            p.held[t] -= amount;\n', '')], 'stage2_m_move_free'),
 ('MV2', 'toMargin: the margin row paid on 0x23', [(TW, '            debit_spot(act.w, sender, token, &to, amount, TERMS_MARGIN, &leg)?;\n', '            debit_spot(act.w, sender, token, &to, amount, TERMS_SPOT, &leg)?;\n')], 'stage2_m_move_free'),
 ('MV3', 'withdrawMargin pays the spot row, not the own balance', [(TW, '            let (to, terms) = if which == Move::ToSpot {\n', '            let (to, terms) = if true {\n')], 'stage2_m_move'),
 ('MV4', 'a move out of more than is counted is not refused', [(TW, '            if p.held[t] < amount {\n                return Err(NO_FUNDS);\n            }\n', '')], 'stage2_m_move_refusals'),
 ('MV5', 'a token that is not the market\'s is taken as its quote', [(TW, '        Err("not this market\'s token")\n', '        Ok(1)\n')], 'stage2_m_move_refusals'),
 ('MV6', 'toMargin counts the amount twice (I9)', [(TW, '            p.held[t] = add(p.held[t], amount)?;\n', '            p.held[t] = add(add(p.held[t], amount)?, amount)?;\n')], 'stage2_m_move_free'),
 ('MV7', 'toMargin writes a debt share nobody borrowed (the audit: I7)', [(TW, '            p.held[t] = add(p.held[t], amount)?;\n', '            p.held[t] = add(p.held[t], amount)?;\n            p.ds[t] = 1;\n')], 'stage2_m_move_free'),
 ('MV8', 'toMargin sends its amount in three transfers (I13)', [(TW, '            debit_spot(act.w, sender, token, &to, amount, TERMS_MARGIN, &leg)?;\n', '            debit_spot(\n                act.w,\n                sender,\n                token,\n                &to,\n                amount - amount / 2 - amount / 4,\n                TERMS_MARGIN,\n                &leg,\n            )?;\n            debit_spot(act.w, sender, token, &to, amount / 2, TERMS_MARGIN, &leg)?;\n            debit_spot(act.w, sender, token, &to, amount / 4, TERMS_MARGIN, &leg)?;\n')], 'stage2_m_move_free'),
 ('MV9', 'a position that is all zero keeps its row', [(D, '        if p == Position::default() {\n            self.w.del_position(who, self.m.id);\n        } else {\n            self.w.put_position(&p.row(who, self.m.id));\n        }\n', '        self.w.put_position(&p.row(who, self.m.id));\n')], 'stage2_m_'),
 ('MV10', 'toMargin, toSpot, withdrawMargin run no clock step', [(TW, 'pub fn moves<W: World>(w: &mut W, which: Move, market: u32, token: u32, amount: u64) -> R<()> {\n    let mut act = Act::new(w, market)?;\n', 'pub fn moves<W: World>(w: &mut W, which: Move, market: u32, token: u32, amount: u64) -> R<()> {\n    let mut act = Act::quiet(w, market)?;\n    act.open = act.w.config2().open;\n')], 'stage2_m_move_free'),
 # ---- clock ("the average fed the price AFTER the block's first trade")
 ('CK1', 'clock: the average is fed the price AFTER the block\'s first trade', [
     (R, '                self.clock = ClockRow {\n                    market: id,\n                    time: now,\n                    slow: math::slow_after(c.slow, x, y, self.params.slowWindow, dt),\n                    cover_turn: c.cover_turn,\n                };\n', '                let _ = (x, y, dt);\n                self.clock = c;\n                self.stepped = true;\n                return Ok(());\n'),
     (R, '        if self.stepped {\n', '        if self.stepped {\n            if self.now > self.clock.time {\n                let dt = self.now - self.clock.time;\n                self.clock = ClockRow {\n                    market: self.m.id,\n                    time: self.now,\n                    slow: math::slow_after(\n                        self.clock.slow,\n                        self.p.x,\n                        self.p.y,\n                        self.params.slowWindow,\n                        dt,\n                    ),\n                    cover_turn: self.clock.cover_turn,\n                };\n                self.w.put_clock(&self.clock);\n            }\n')], 'stage2_clock'),
 ('CK2', 'clock: a gap between blocks counts as one second', [(R, '                let dt = now - c.time;\n', '                let dt = (now - c.time).min(1);\n')], 'stage2_clock_gaps'),
 ('CK3', 'poke does not step the clock', [(TW, '    Act::new(w, market)?.done()\n', '    Act::quiet(w, market)?.done()\n')], 'stage2_clock_average'),
 ('CK4', 'createMarket: the average starts at zero, not at the pool\'s price', [(R, '        slow: math::slow_at(p.x, p.y),\n', '        slow: 0,\n')], 'stage2_clock_average'),
 ('CK5', 'clockChanged is not said', [(R, '        if self.stepped {\n', '        if false {\n')], 'stage2_clock_average'),
 ('CK6', 'cancel, claim and cancelAll step the clock', [
     (R, '    } else {\n        Act::quiet(w, market)?\n    };\n    act.cancel_or_claim(order, claim)?;\n', '    } else {\n        Act::new(w, market)?\n    };\n    act.cancel_or_claim(order, claim)?;\n'),
     (R, 'pub fn cancel_all<W: World>(w: &mut W, market: u32) -> R<CancelAllOut> {\n    let mut act = Act::quiet(w, market)?;\n', 'pub fn cancel_all<W: World>(w: &mut W, market: u32) -> R<CancelAllOut> {\n    let mut act = Act::new(w, market)?;\n')], 'the_actions_c1_leaves_out'),
 # ---- the fixed order of events, and who is sent them
 ('EV1', 'events: an action says clockChanged before paramsChanged', [
     (R, '    pub fn done(mut self) -> R<()> {\n', '    pub fn done(mut self) -> R<()> {\n        if self.stepped {\n            self.w.emit(Event::ClockChanged(self.clock.clone()));\n        }\n'),
     (R, '        }\n        if self.stepped {\n            self.w.emit(Event::ClockChanged(self.clock.clone()));\n', '')], 'stage2_params_set'),
 ('EV2', 'events: createMarket says clockChanged before paramsChanged', [(R, '    w.emit(Event::ParamsChanged(id, params));\n    w.emit(Event::ClockChanged(clock));\n    w.index(pool_record(&p, now));\n', '    w.emit(Event::ClockChanged(clock));\n    w.emit(Event::ParamsChanged(id, params));\n    w.index(pool_record(&p, now));\n')], 'stage2_clock_average'),
 ('EV3', 'positionChanged is sent to everybody', [(C, '                stream(\n                    &Audience::of(&[p.account.value]),\n                    ui::POSITION_CHANGED,\n                    &psio::to_pssz(&e),\n                );\n', '                stream(&Audience::Public, ui::POSITION_CHANGED, &psio::to_pssz(&e));\n')], 'stage2_m_credit'),
 # ---- band ("the band applied to level legs")
 ('B1', 'band: applied to level legs (a pool beyond the band stops the level leg too)', [
     (R, '                let d = l.left.min(g.r);\n', '                let d = if band.bounds() && !band.buy_fits(x, y, 1) {\n                    0\n                } else {\n                    l.left.min(g.r)\n                };\n'),
     (R, '                let d = l.left.min(math::max_base(g.r, p));\n', '                let d = if band.bounds() && !band.sell_fits(x, y, 1) {\n                    0\n                } else {\n                    l.left.min(math::max_base(g.r, p))\n                };\n')], 'stage2_band_level_beyond'),
 ('B2', 'band: a buy\'s pool leg is not bounded', [(R, '                    let dx = band.buy_leg(x, y, free);\n', '                    let dx = free;\n')], 'stage2_band'),
 ('B3', 'band: a sell\'s pool leg is not bounded', [(R, '                    let dx = band.sell_leg(x, y, free);\n', '                    let dx = free;\n')], 'stage2_band'),
 ('B4', 'band: applied while the part BAND is closed', [(R, '        if self.open & part::BAND == 0 || self.params.speedPpm == 0 {\n', '        if self.params.speedPpm == 0 {\n')], 'stage2_'),
 ('B5', 'band: a speed of 0 is a band of no width, not no band', [(R, '        if self.open & part::BAND == 0 || self.params.speedPpm == 0 {\n', '        if self.open & part::BAND == 0 {\n')], 'stage2_band_speed_zero'),
 ('B6', "band: the reference is the pool's own price, not the average", [(R, '        Band::of(self.p.x, self.p.y, self.clock.slow, self.params.speedPpm).lent(lent)\n', '        Band::of(\n            self.p.x,\n            self.p.y,\n            math::slow_at(self.p.x, self.p.y),\n            self.params.speedPpm,\n        )\n        .lent(lent)\n')], 'stage2_band'),
 ('B7', 'band: the conversion of an entry is not bounded', [
     (R, '                        let dx = math::largest(hi, |dx| {\n                            math::sell_fits(x, y, dx, bound) && even(dx) && band.sell_fits(x, y, dx)\n                        });\n', '                        let dx =\n                            math::largest(hi, |dx| math::sell_fits(x, y, dx, bound) && even(dx));\n'),
     (R, '                        let dx = math::largest(hi, |dx| {\n                            math::buy_fits(x, y, dx, bound) && even(dx) && band.buy_fits(x, y, dx)\n                        });\n', '                        let dx =\n                            math::largest(hi, |dx| math::buy_fits(x, y, dx, bound) && even(dx));\n')], 'stage2_band_enter_and_order'),
 ('B8', 'stopped: 3 is never said', [(R, '        } else if l.band_cut {\n', '        } else if false {\n')], 'stage2_band'),
 ('B9', 'band: the upper edge twice as far', [(M, '            rq as u128 * (PPM + self.speed as u128),\n', '            rq as u128 * (PPM + 2 * self.speed as u128),\n')], 'stage2_band'),
 ('B10', 'band: the lower edge twice as far', [(M, '            rq as u128 * PPM.saturating_sub(self.speed as u128),\n', '            rq as u128 * PPM.saturating_sub(2 * self.speed as u128),\n')], 'stage2_band'),
 ('I6', 'a buy from the pool costs the floor, not the ceiling (X * Y falls)', [(M, '    mul_div_ceil64(y, dx, x - dx)\n', '    mul_div_floor64(y, dx, x - dx)\n')], 'stage2_clock_gaps'),
 # ---- params ("accepting a maintenance cushion under 1.1 times the speed limit")
 ('PA1', 'params: a maintenance cushion under 1.1 times the speed limit is accepted', [(P, '            && (p.maintenanceMarginPpm - PPM) as u64 * 10 >= p.speedPpm as u64 * 11\n', '')], 'stage2_params_bad_each'),
 ('PA1u', 'the same, against the unit test of the defaults', [(P, '            && (p.maintenanceMarginPpm - PPM) as u64 * 10 >= p.speedPpm as u64 * 11\n', '')], 'the_defaults_are_accepted'),
 ('PA2', 'setParams: anybody may set a market\'s parameters', [(TW, 'pub fn set_params<W: World>(w: &mut W, market: u32, params: MarginParams) -> R<()> {\n    if w.sender() != w.ex() {\n', 'pub fn set_params<W: World>(w: &mut W, market: u32, params: MarginParams) -> R<()> {\n    if false {\n')], 'stage2_params_set'),
 ('PA3', 'setParams: the market\'s clock step runs with the NEW values', [(TW, '    }\n    let mut act = Act::new(w, market)?;\n', '    }\n    if w.market(market).is_some() {\n        w.put_params(market, &params);\n    }\n    let mut act = Act::new(w, market)?;\n')], 'stage2_params_set'),
 ('PA4', 'setParams(0): the defaults are not stored', [(TW, '        c.defaults = params;\n', '')], 'stage2_params_set'),
 ('PA5', 'a new market starts with the constant defaults, not the service\'s', [(R, '    let params = w.config2().defaults;\n', '    let params = MarginParams::DEFAULTS;\n')], 'stage2_params_set'),
 # ---- rule 21's tie, a fault a line (the model's TieBandOff, CushionNotTied, TieInterest, LeastUnderFloor)
 ('PA6', 'tie (1): the band may be off where something can be borrowed', [(P, '            || (p.speedPpm >= 1\n', '            || (true\n')], 'stage2_tie_band_off'),
 ('PA7', 'tie (2): the cushion is not held against the speed limit at the debt limit', [(P, '                && cushion * (PPM as u128).saturating_sub(p.debtLimitPpm as u128) * 10\n                    >= p.speedPpm as u128 * 11 * PPM as u128\n', '                && true\n')], 'stage2_tie_cushion'),
 ('PA8', 'tie (3): one clock step\'s interest is not held against the cushion', [(P, '                && p.rateCeilingPpm as u128 * p.accrueMax as u128 * 10 <= cushion * YEAR as u128\n', '                && true\n')], 'stage2_tie_interest'),
 ('PA9', 'tie (4): a least position under its floor is accepted', [(P, '                && p.least_position_floor()\n                    .is_some_and(|floor| p.minPosition as u64 >= floor))\n', '                && true)\n')], 'stage2_least_floor'),
 ('PA9u', 'the same, against the unit test of the tie', [(P, '                && p.least_position_floor()\n                    .is_some_and(|floor| p.minPosition as u64 >= floor))\n', '                && true)\n')], 'the_tie_holds_where'),
 ('PA10', 'the least position of the defaults is 0, not 10,000', [(P, '        minPosition: 10_000,\n', '        minPosition: 0,\n')], 'stage2_params_set'),
 # ---- rule 21, G: at least one cover step an action (the model's CoversNone)
 ('PA11', 'rule 21: no cover step an action is accepted', [(P, '            && (1..=8).contains(&p.coversPerAction)\n', '            && (0..=8).contains(&p.coversPerAction)\n')], 'stage2_tie_covers_per_action'),
 ('PA11u', 'the same, against the unit test of the defaults', [(P, '            && (1..=8).contains(&p.coversPerAction)\n', '            && (0..=8).contains(&p.coversPerAction)\n')], 'the_defaults_are_accepted'),
 # ---- rule 20
 ('SO1', 'setOpen: anybody', [(TW, 'pub fn set_open<W: World>(w: &mut W, bits: u32) -> R<()> {\n    if w.sender() != w.ex() {\n', 'pub fn set_open<W: World>(w: &mut W, bits: u32) -> R<()> {\n    if false {\n')], 'set_open_is_exs'),
 ('SO2', 'setOpen: a part the build lacks can be opened', [(TW, '    if bits & !part::BUILT != 0 {\n', '    if false {\n')], 'set_open_is_exs'),
 ('SO3', 'setOpen: a part that is never cleared can be cleared', [(TW, '        || c.open & part::KEPT & !bits != 0;\n', '        || false;\n')], 'set_open_is_exs'),
 ('SO4', 'setOpen: the same value again says nothing', [(TW, '    }\n    c.open = bits;\n', '    }\n    if c.open == bits {\n        return Ok(());\n    }\n    c.open = bits;\n')], 'set_open_is_exs'),
 ('SO5', 'openChanged says every part is built', [(TW, '        built: part::BUILT,\n', '        built: 1023,\n')], 'set_open_is_exs'),
 ('SO5v', 'the same, against a vector', [(TW, '        built: part::BUILT,\n', '        built: 1023,\n')], 'stage2_m_credit_deposits'),
 ('SO5b', "`built` falls behind the model's: LEND is not among the parts this build says it has (the vectors' own `built`, 63, is what the final `config { open built }` and event 17 are held to; a driver that holds them to the build's own constant is green here)", [(P, '    pub const BUILT: u32 = MARGIN | BAND | BORROW | COVER | LEND | QUEUE;\n', '    pub const BUILT: u32 = MARGIN | BAND | BORROW | COVER | QUEUE;\n')], 'stage2_band_speed_zero'),
 ('SO6', 'the query marginOpen is the constant false', [(Q, '                margin_open: ex::tables::Config2Table::with_service(EX)\n                    .get_index_pk()\n                    .get(&())\n                    .is_some_and(|c| c.open & ex::params::part::MARGIN != 0),\n', '                margin_open: false,\n')], 'set_open_is_exs'),
 ('SO7', 'the margin account\'s actions do not ask whether MARGIN is open', [(TW, '    if open & part::MARGIN == 0 {\n', '    if false {\n')], 'stage2_open_bits_closed_texts'),
 # ---- the upgrade from stage 1
 ('UP1', 'upgrade: two tables of stage 1 change places (a table moved to an index no table has does not build: the table macro refuses a gap)', [
     (L, '    #[table(name = "TokenTable", index = 3)]\n', '    #[table(name = "TokenTable", index = 4)]\n'),
     (L, '    #[table(name = "LevelTable", index = 4)]\n', '    #[table(name = "LevelTable", index = 3)]\n')], 'upgrade::'),
 ('UP2', 'upgrade: an old market gets the constant defaults, not the defaults as they stand', [
     (R, '                self.w.put_params(id, &config.defaults);\n', '                self.w.put_params(id, &MarginParams::DEFAULTS);\n'),
     (R, '                config.defaults\n', '                MarginParams::DEFAULTS\n')], 'upgrade::'),
 ('UP3', 'upgrade: an old market\'s average starts at zero', [(R, '                    slow: math::slow_at(x, y),\n', '                    slow: 0,\n')], 'upgrade::'),
 ('UP4', 'upgrade: exitPool reads atLeast in another order than stage 1 packs it', [(L, 'pub struct Pair {\n    pub base: u64,\n    pub quote: u64,\n}\n', 'pub struct Pair {\n    pub quote: u64,\n    pub base: u64,\n}\n')], 'upgrade::'),
 ('UP5', 'upgrade: an old market\'s parameters are written and not said (no event 16)', [(R, '                self.params_said = true;\n', '')], 'upgrade::'),
]

# ---- SUB-STAGE 2f (the exit queue), with two faults of 2a that the vectors do not catch (O4, T3: direct tests)
# and the stage 1 page (PG1).
FAULTS_2F = [
 # ---- the named faults of the families (vectors-2.md)
 ('Q1', 'exit-queue: paying by whole shares with no carried fraction', [(QU, '                q.qcarry = (num % den) as u64;\n', '                q.qcarry = 0;\n')], 'stage2_exit_queue'),
 ('Q2', 'exit-net: the entrant\'s shares that netted are minted to it again', [(R, '        self.slice(Some(sh))?;\n', '        let netted = self.slice(Some(sh))?;\n        if netted > 0 {\n            self.w.mint(self.m.share_token, netted);\n            pay_person(\n                self.w,\n                self.m.share_token,\n                &Address::own(self.ex),\n                self.sender,\n                netted,\n                &leg,\n            );\n        }\n')], 'stage2_exit_net'),
 ('Q3', 'exit-claim: the retired shares are burnt at the slice, not at the claim', [(QU, '            q.retired = add(q.retired, retired)?;\n', '            let leg = Leg {\n                w: "exit",\n                mk: self.m.id,\n                ..Default::default()\n            };\n            send(\n                self.w,\n                self.m.share_token,\n                &queue_row(self.ex, self.m.id),\n                &Address::own(self.ex),\n                retired,\n                TERMS_OWN,\n                &leg,\n            );\n            self.w.burn(self.m.share_token, retired);\n')], 'stage2_exit_claim'),
 ('Q4', 'rule 18 (b): the accumulator kept in 64 fraction bits', [(QU, '                let (step, rem) = w(pay)\n                    .shl(QACC_BITS)\n                    .add(wide(&gen.rem[t]))\n                    .divrem(w(gen.qs));\n', '                let (step, rem) = (\n                    w(((pay as u128) << 64) / gen.qs).shl(QACC_BITS - 64),\n                    wide(&gen.rem[t]),\n                );\n')], 'stage2_exit_'),
 ('Q5', 'rule 18s: a slice\'s remainder dropped', [(QU, '                    (Some(acc), Some(rem)) => next[t] = (acc, rem),\n', '                    (Some(acc), Some(_)) => next[t] = (acc, Uint256::ZERO),\n')], 'stage2_exit_'),
 ('Q6', 'rule 18 (c): the bound of 2^112 stake units not looked at', [(QU, '        let takes = |gen: &Gen, shares: u64| {\n            part128(shares, gen.qs, gen.qr)\n                .is_some_and(|u| u > 0 && gen.qs.checked_add(u).is_some_and(|s| s < QS_LIMIT))\n        };\n', '        let takes = |gen: &Gen, shares: u64| part128(shares, gen.qs, gen.qr).is_some_and(|u| u > 0);\n')], 'stage2_exit_queue_bound'),
 ('Q7', 'rule 18 (d): a generation opened beyond exit_generations_max', [(QU, '                if q.live.len() as u32 >= self.params.exitGenerationsMax {\n', '                if false {\n')], 'stage2_exit_queue_busy'),
 ('Q8', 'rule 18s: a slice paid oldest first, not pro rata', [(QU, '        let mut parts: Vec<u64> = gens\n            .iter()\n            .map(|g| (n as u128 * g.qr as u128 / waiting) as u64)\n            .collect();\n', '        let mut parts: Vec<u64> = Vec::new();\n        let mut rest = n;\n        for g in &gens {\n            let k = rest.min(g.qr);\n            rest -= k;\n            parts.push(k);\n        }\n')], 'stage2_exit_'),
 ('Q9', 'rule 18s: the shares a slice cannot split given to the newest first', [(QU, '        for (i, g) in gens.iter().enumerate() {\n', '        for (i, g) in gens.iter().enumerate().rev() {\n')], 'stage2_exit_'),
 ('Q10', 'rule 18s: the shares a slice cannot split all given to the oldest', [(QU, '            if left > 0 && parts[i] < g.qr {\n                parts[i] += 1;\n                left -= 1;\n            }\n', '            let k = left.min(g.qr - parts[i]);\n            parts[i] += k;\n            left -= k;\n')], 'stage2_exit_'),
 ('Q11', 'rule 18 (e): a row that moves is counted in both generations', [(QU, '                old.qr -= back;\n', '')], 'stage2_exit_'),
 ('Q12', 'rule 18b: a generation\'s rounding added to the reserves, not the pot', [(QU, '        self.p.fx = add(self.p.fx, gen.due[0])?;\n        self.p.fy = add(self.p.fy, gen.due[1])?;\n', '        self.p.x = add(self.p.x, gen.due[0])?;\n        self.p.y = add(self.p.y, gen.due[1])?;\n')], 'stage2_exit_'),
 # ---- the model's other planted faults of rule 18
 ('Q13', '18s: the gap is not capped by exit_gap_cap', [(QU, '                let gap = self\n                    .now\n                    .saturating_sub(q.paid_at)\n                    .min(self.params.exitGapCap);\n', '                let gap = self.now.saturating_sub(q.paid_at);\n')], 'stage2_exit_queue_gap_cap'),
 ('Q14', "18s: the slice is not cut to the pool's floors", [(D, '        if r[0] < self.floors[0] || r[1] < self.floors[1] {\n            return false;\n        }\n        let within = (0..2).all(|t| {\n', '        let within = (0..2).all(|t| {\n')], 'stage2_exit_queue_floors'),
 ('Q15', '18 (f): units not pro rata (2^32 a share in every generation)', [(QU, '        let units = if gen.qs == 0 {\n', '        let units = if true {\n')], 'stage2_exit_'),
 ('Q16', '18b: a swept generation\'s rounding stays in EXITDUE', [(QU, '        q.due_base = q.due_base.checked_sub(gen.due[0]).ok_or(FAULT)?;\n        q.due_quote = q.due_quote.checked_sub(gen.due[1]).ok_or(FAULT)?;\n        self.p.fx = add(self.p.fx, gen.due[0])?;\n        self.p.fy = add(self.p.fy, gen.due[1])?;\n', '        let _ = q;\n')], 'stage2_exit_'),
 ('Q17', '18c: a cancel does not lower QR by the shares it returns', [(QU, '            gen.qr -= returned;\n', '')], 'stage2_exit_claim'),
 ('Q18', '18b: a claim does not write down what it paid', [(QU, '            e.taken[t] = had[t];\n            e.owed[t] = 0;\n', '')], 'stage2_exit_claim'),
 ('Q19', 'rule 21: the carried part of a share kept when exit_day changes', [(TW, '        act.drop_carry();\n', '        let _ = &act;\n')], 'stage2_exit_queue_carry_after_params'),
 ('Q20', 'event 12 says the shares that left, not the shares that wait', [(QU, '                qr: a.1,\n', '                qr: b.1.abs_diff(a.1),\n')], 'stage2_exit_'),
 # ---- what else the rules say
 ('Q21b', '4n: the entry\'s slice drops the part of a share the rate carried (qcarry)', [(QU, '            Some(shares) => (shares as u128).min(waiting) as u64,\n', '            Some(shares) => {\n                q.qcarry = 0;\n                (shares as u128).min(waiting) as u64\n            }\n')], 'an_entry_that_nets_keeps_the_part_of_a_share_the_rate_carried'),
 ('Q22', '4n: no slice at an entry', [(R, '        self.slice(Some(sh))?;\n', '        let _ = sh;\n')], 'stage2_exit_net'),
 ('Q23', '18b: claimExit runs no clock step', [(QU, '    let mut act = Act::new(w, market)?;\n', '    let mut act = Act::quiet(w, market)?;\n    act.params = act.w.params(market).unwrap_or(MarginParams::DEFAULTS);\n')], 'stage2_exit_claim'),
 ('Q24', 'event 14 is sent to everybody', [(C, '                stream(\n                    &Audience::of(&[x.account.value]),\n                    ui::EXIT_CHANGED,\n                    &psio::to_pssz(&e),\n                );\n', '                stream(&Audience::Public, ui::EXIT_CHANGED, &psio::to_pssz(&e));\n')], 'stage2_exit_claim'),
 ('Q25', 'exitPool pays at once (rule 5) although QUEUE is open', [(R, '    if act.open & part::QUEUE != 0 {\n', '    if false {\n')], 'stage2_exit_queue_pin'),
 ('Q26', 'claimExit while QUEUE is closed is not answered `not open`', [(QU, '    if w.config2().open & part::QUEUE == 0 {\n        return Err(NOT_OPEN);\n    }\n', '')], 'stage2_open_bits_closed_texts'),
 ('Q27', '18b: the last exit row does not burn all that is retired', [(QU, "        if goes && q.rows == 1 {\n            // The market's last EXIT row: nothing retired stays behind it.\n            burn = q.retired;\n        }\n", '')], 'the_last_leaver_burns_every_retired_share'),
 ('Q28', '18b: `nothing to claim` is not answered', [(QU, '        if !goes && pays == [0, 0] && burn == 0 {\n            return Err("nothing to claim");\n        }\n', '')], 'stage2_exit_'),
 ('Q29', '18b: the burn counts what still waits rounded down', [(QU, '                .div_ceil(w(gen.qs))\n', '                .div_floor(w(gen.qs))\n')], 'stage2_exit_'),
 ('Q30', '18 (e): a row that moves leaves what it is owed in the old generation\'s due', [(QU, '                old.due[t] = old.due[t].checked_sub(e.owed[t]).ok_or(FAULT)?;\n', '                let _ = &old.due[t];\n')], 'stage2_exit_'),
 ('Q31', '18 (d): a first generation does not start the queue\'s clock (paid_at, qcarry)', [(QU, '                if q.live.is_empty() {\n                    q.paid_at = now;\n                    q.qcarry = 0;\n                }\n', '                let _ = now;\n')], 'stage2_exit_'),
 ('Q32', '18 (e): a further request always opens a new generation', [(QU, '        let stays =\n            e.g != 0 && e.g == q.qg && newest.as_ref().is_some_and(|gen| takes(gen, shares));\n', '        let stays = false && newest.as_ref().is_some_and(|gen| takes(gen, shares));\n')], 'a_further_request_stays_in_the_generation_that_takes_joiners'),
 ('Q33', '18s: 18s pays at the pool\'s figures AFTER the generations before it', [(QU, '            let outs = [(part(x, k), part(fx, k)), (part(y, k), part(fy, k))];\n', '            let part = |a: u64, k: u64| math::mul_div_floor64(a, k, t - retired) as u64;\n            let outs = [\n                (part(x - out[0], k), part(fx - out[1], k)),\n                (part(y - out[2], k), part(fy - out[3], k)),\n            ];\n')], 'every_generation_of_a_slice_is_paid_at_the_figures_before_the_slice'),
 ('Q34', '18: the request\'s shares stay in the spot row', [(QU, '        debit_spot(\n            self.w,\n            sender,\n            self.m.share_token,\n            &queue_row(ex, market),\n            shares,\n            TERMS_QUEUE,\n            &leg,\n        )\n', '        let _ = (ex, sender, &leg);\n        Ok(())\n')], 'stage2_exit_queue_pin'),
 ('Q35', '18c: the shares returned stay in shares_in', [(QU, '            e.shares_in = e.shares_in.saturating_sub(returned).max(e.burnt);\n', '')], 'stage2_exit_claim'),
 # ---- I13, the transfers of section 6
 ('Q36', 'I13: exitPool sends the shares in two transfers', [(QU, '            shares,\n', '            shares / 2,\n            TERMS_QUEUE,\n            &leg,\n        )?;\n        debit_spot(\n            self.w,\n            sender,\n            self.m.share_token,\n            &queue_row(ex, market),\n            shares - shares / 2,\n')], 'stage2_exit_queue_pin'),
 ('Q37', 'I13: claimExit sends the burn in two transfers', [(QU, '            burn,\n', '            burn / 2,\n            TERMS_OWN,\n            &leg,\n        );\n        send(\n            self.w,\n            self.m.share_token,\n            &queue,\n            &Address::own(ex),\n            burn - burn / 2,\n')], 'stage2_exit_claim'),
 ('Q38', 'I13: cancelExit returns the shares in two transfers', [(QU, '        pay_person(self.w, self.m.share_token, &queue, sender, returned, &leg);\n', '        pay_person(\n            self.w,\n            self.m.share_token,\n            &queue,\n            sender,\n            returned / 2,\n            &leg,\n        );\n        pay_person(\n            self.w,\n            self.m.share_token,\n            &queue,\n            sender,\n            returned - returned / 2,\n            &leg,\n        );\n')], 'stage2_exit_claim_cancel'),
 # ---- the audit's own lines (bench.rs)
 ('Q39', 'audit: the stored list of live generations is not kept at a slice', [(QU, '            q.live = gens.iter().filter(|g| g.qr > 0).map(|g| g.g).collect();\n', '')], 'stage2_exit_'),
 ('Q40', 'audit: the queue\'s count of exit rows is not lowered', [(QU, '            q.rows -= 1;\n', '')], 'stage2_exit_claim'),
 ('Q41', 'audit: a row that goes leaves its stake in QS', [(QU, '            gen.qs = gen.qs.checked_sub(e.stake).ok_or(FAULT)?;\n', '')], 'stage2_exit_claim'),
 ('Q42', 'audit: a claim does not lower EXITDUE', [(QU, '        q.due_base = q.due_base.checked_sub(pays[0]).ok_or(FAULT)?;\n        q.due_quote = q.due_quote.checked_sub(pays[1]).ok_or(FAULT)?;\n', '')], 'stage2_exit_claim'),
 ('Q43', 'audit: a slice does not raise EXITDUE (I1\')', [(QU, '            (q.due_base, q.due_quote) = (due[0], due[1]);\n', '')], 'stage2_exit_queue_pin'),
 ('Q44', 'audit: a slice does not count the shares it retires (I5\')', [(QU, '            q.retired = add(q.retired, retired)?;\n', '            let _ = add(q.retired, retired)?;\n')], 'stage2_exit_queue_pin'),
 ('Q45', 'audit: a generation is removed while a row of it is left', [
     (QU, '            if gen.n == 0 {\n', '            if gen.n <= 1 {\n'),
     (QU, '                self.sweep_gen(&mut q, &gen)?;\n', '')], 'stage2_exit_claim'),
 # ---- the final queries (driver2::stored)
 ('Q46', 'query: what an exit may claim leaves out what it brought along (exit_figures)', [(QU, '        .checked_sub(e.taken_base)?\n        .checked_add(e.owed_base)?;\n', '        .checked_sub(e.taken_base)?;\n')], 'what_an_exit_may_claim_is_what_the_claim_pays'),
 ('Q47', 'query: the queue\'s row is written only when a share was retired', [(QU, '        if now != stored {\n', '        if (\n            now.retired,\n            &now.live,\n            now.rows,\n            now.qg,\n            now.due_base,\n            now.due_quote,\n        ) != (\n            stored.retired,\n            &stored.live,\n            stored.rows,\n            stored.qg,\n            stored.due_base,\n            stored.due_quote,\n        ) {\n')], 'stage2_exit_'),
 # ---- the upgrade, and the build's own parts
 ('Q48', 'upgrade: on an upgraded chain exitPool pays at once although QUEUE is open', [(R, '    if act.open & part::QUEUE != 0 {\n', '    if false {\n')], 'a_stage_1_chain_upgrades'),
 # ---- left of 2a and 2b: the two faults no test caught, and the stage 1 page
 ('O4', 'openMargin opens the other token\'s row too', [(TW, '        w.open_row(token, &at, TERMS_MARGIN);\n', '        w.open_row(token, &at, TERMS_MARGIN);\n    }\n    let other = if token == m.base { m.quote } else { m.base };\n    if !w.look(other, &at).exists {\n        w.open_row(other, &at, TERMS_MARGIN);\n')], 'direct2::'),
 ('T3', '9m: a margin take is checked against the SPOT row', [(R, '        if !self.margin {\n', '        if true {\n')], 'direct2::'),
 ('PG1', 'the stage 1 plugin takes an event it has no number for as configChanged', [(PL, '        },\n        _ => return None,\n', '        },\n        _ => Ev::ConfigChanged { max_levels: 1 },\n')], 'a_stage_1_picture_passes_over'),
 # ---- rule 4b's read under stage 2 (actions-2.md, the note of 19 Dec at rule 4; the model's ProportionStepsClock)
 ('PR1', 'the read measures the pool by its row of the token service (which holds the exit queue\'s dues too)', [(R, '    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n', '    let m = w.market(market).ok_or(NO_MARKET)?;\n    let mut p = w.pool(market).ok_or(NO_MARKET)?;\n    let row = pool_row(w.ex(), market);\n    p.x = w.look(m.base, &row).amount - p.fx;\n    p.y = w.look(m.quote, &row).amount - p.fy;\n    proportion(&m, &p, token, amount)\n')], 'the_read_measures_the_pool_by_its_figures'),
 ('PR2', 'the read steps the market\'s clock', [(R, '    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n', '    Act::new(w, market)?.done()?;\n    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n')], 'the_read_is_no_clock_step'),
 ('PR2w', 'the same, against the world that writes down what it is asked', [(R, '    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n', '    Act::new(w, market)?.done()?;\n    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n')], 'the_read_asks_for_the_market_and_its_pool'),
 ('PR2v', 'the same, against a stage 1 vector (the picture holds stage 2\'s rows)', [(R, '    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n', '    Act::new(w, market)?.done()?;\n    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n')], 'vector_proportion_at_a_level'),
 ('PR2u', 'the same, on a market from before the upgrade', [(R, '    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n', '    Act::new(w, market)?.done()?;\n    let m = w.market(market).ok_or(NO_MARKET)?;\n    let p = w.pool(market).ok_or(NO_MARKET)?;\n    proportion(&m, &p, token, amount)\n')], 'a_stage_1_chain_upgrades'),
 # ---- the rig: the model's people on a chain (tests/src/people.rs)
 ('RG1', 'rig: the pool of names is handed out as it comes, not in the order of its account numbers', [(PE, '        pool.sort_by_key(|name| number(name));\n', '')], 'the_people_are_handed_names'),
 ('RG1v', 'the same: no vector is played under names that disagree with the numbers', [(PE, '        pool.sort_by_key(|name| number(name));\n', '')], 'stage2_m_credit_deposits'),
 ('RG2', 'rig: the pool is put in the order of its NAMES (red only under numbers that do not follow the text: this tree\'s do)', [(PE, '        pool.sort_by_key(|name| number(name));\n', '        pool.sort();\n')], 'the_people_are_handed_names'),
 ('RG3', 'join rig: a person whose name and number disagree with the people it has is taken', [(RIG, '        super::super::people::in_both_orders(&names, number)?;\n', '')], 'the_rig_takes_no_person'),
 ('RG4', "join rig: a person is judged by the text of the account's number, not by the spelling the model knows them by (a hashed name's text is `#` and the number, which stands elsewhere among the names)", [(RIG, '        let mut names = self.people.clone();\n', '        let mut names: Vec<String> = self.b.accounts.iter().map(|a| a.to_string()).collect();\n')], 'a_person_whose_name_is_hashed'),
]

# ---- SUB-STAGES 2c AND 2d (what is owed, interest and the rate, borrowing, payBack, the weakest index, the
# cover step, K1, rule 14, the service's rule at K5 and K6). Where a fault names "the audit", the driver's audit
# of the step is what must say it, before the vector's own figures are compared.
FAULTS_2CD = [
 # ---- borrowing (9m, M2 to M4)
 ('BW1', "9m: a borrow does not raise SD (the audit: I1', I7)", [(D, '        d.sd = add(d.sd, b)?;\n        p.held[t] = add(p.held[t], b)?;\n', '        p.held[t] = add(p.held[t], b)?;\n')], 'stage2_borrow_shares'),
 ('BW2', '9m: the first debt of a token gets b shares, not b * 2^32', [(FG, '        Some((b as u128) << 32)\n', '        Some(b as u128)\n')], 'stage2_borrow_shares'),
 ('BW3', 'M4 (a): the creation margin is not asked', [(D, '        if !fig::worth_creation(c, d, r[t], r[c_t], par.creationMarginPpm) {\n            return Err(OVER_LIMIT);\n        }\n', '')], 'stage2_creation_margin'),
 ('BW4', 'M4 (b): the pool alone is not asked', [(D, '        if !alone.inside(c, d, 0) {\n            return Err(OVER_LIMIT);\n        }\n', '')], 'stage2_creation_pool_alone'),
 ('BW5', 'M4 (c): M3 is not asked of new debt', [(D, '        // (c) M3.\n        if !self.inside(p) {\n            return Err(OVER_LIMIT);\n        }\n', '        // (c) M3.\n')], 'stage2_'),
 ('BW6', 'M4 (d): the debt limit is not asked', [(D, '        if sd as u128 * PPM as u128 > par.debtLimitPpm as u128 * can as u128 {\n            return Err("over the debt limit");\n        }\n', '        let _ = (sd, can);\n')], 'stage2_creation_limits'),
 ('BW7', 'M4 (e): the least debt is not asked', [(D, '        if (d as u128) < math::mul_div_ceil64(r[t], par.minDebtPpm as u64, PPM) {\n            return Err("debt too small");\n        }\n', '')], 'stage2_creation_limits'),
 ('BW8', 'M4 (g): the weakest of another account is not protected', [(D, '            && self.weakest_other_inside(t) == Some(false)\n', '            && false\n')], 'stage2_creation_protect_weakest'),
 ('BW9', 'M4 (h): a take opens a position under the least position', [(R, "            // M4 (h): a position that owes after its owner's own take is of size.\n            self.sized(&p)?;\n", "            // M4 (h): a position that owes after its owner's own take is of size.\n")], 'stage2_least_position'),
 ('BW10', '9m step 5: a take that took no new debt is not held to its line (M3)', [(R, '                None if !self.inside(&p) => return Err(debt::OVER_LIMIT),\n', '')], 'stage2_'),
 ('BW11', 'M2: what a move brings of the token owed does not repay (the audit: I7)', [(TW, '            act.m2(sender, &mut p, own)?;\n', '')], 'stage2_repay_once_on_deposit'),
 ('BW12', "M2: a repayment of the sender's own that lowers SD by nothing is accepted", [(D, '        if own && r < owes && drop == 0 {\n            return Err("too little to repay");\n        }\n', '')], 'stage2_repay_too_little'),
 ('BW13', "M2: a repayment burns the position's shares and not the market's (the audit: I7)", [(D, '        d.ds -= burn;\n        *ds -= burn;\n', '        *ds -= burn;\n')], 'stage2_repay_part_and_whole'),
 ('BW14', 'M2: a deposit found by a look, or by credit, does not repay', [(D, '        let mut p = self.counted(who);\n        self.m2(who, &mut p, false)?;\n', '        let mut p = self.counted(who);\n')], 'stage2_m_credit_repays'),
 ('BW15', "S2 by the audit: a look's repayment is sent as a move", [(D, '                let leg = Leg {\n                    w: "repay",\n                    mk: self.m.id,\n                    ..Default::default()\n                };\n                let to = self.pool_at();\n', '                let leg = Leg {\n                    w: "move",\n                    mk: self.m.id,\n                    ..Default::default()\n                };\n                let to = self.pool_at();\n')], 'stage2_cover_order_weakest'),
 # ---- rule 12 under the line, and what is taken out waiting for the covers
 ('MV11', 'rule 12: a move out is not held to the line', [(TW, '            if !act.inside(&after) {\n                return Err(debt::OVER_LIMIT);\n            }\n', '')], 'stage2_m_move_line'),
 ('MV12', 'rule 12: a move out may leave a position under the least position', [(TW, '            act.sized(&after)?;\n', '')], 'stage2_'),
 ('MV13', 'rule 12: a move out takes twice what the line was asked of (the audit: I17)', [(TW, '            let mut after = p;\n            after.held[t] -= amount;\n', '            let mut after = p;\n            after.held[t] -= amount;\n            let amount = amount.saturating_mul(2).min(p.held[t]);\n')], 'stage2_m_move_line'),
 ('MV14', 'K1a: what is taken out does not wait for the covers (event 18)', [(TW, '            if act.open & part::COVER != 0 && act.somebody_outside() {\n', '            if false {\n')], 'stage2_hold_read_answers'),
 ('MV15', 'rule 12: a move out makes no cover step first', [(TW, '            act.k1_steps(false)?;\n            let mut p = act.count()?;\n', '            let mut p = act.count()?;\n')], 'stage2_'),
 # ---- interest and the rate (C3, C4, C4b)
 ('IN1', 'C4: twice the interest is charged (the audit: I7)', [(D, '            wanted[t] = i;\n', '            wanted[t] = i.saturating_mul(2);\n')], 'stage2_interest_pin'),
 ('IN2', "C4: the interest is not counted into the fee pot (the audit: I1')", [(D, '                    pot.checked_add(i - il),\n', '                    pot.checked_add(0),\n')], 'stage2_interest_pin'),
 ('IN3', 'C4: what the division leaves is not carried', [(D, '            d.icarry = carry;\n', '            let _ = carry;\n')], 'stage2_'),
 ('IN4', 'C4b: the interest is charged whole (the audit: I16)', [(D, '        let charged = [\n            self.interest_bound(0, wanted[0]),\n            self.interest_bound(1, wanted[1]),\n        ];\n', '        let charged = wanted;\n')], 'stage2_interest_bound'),
 ('IN5', 'C4b: the test without the exact margin of the positions beside the weakest', [(D, '            ff: ff0 + ff0.div_ceil(atoms),\n', '            ff: ff0 + 0 * atoms,\n')], 'stage2_interest_bound'),
 ('IN6', 'C3: the rate steps while BORROW is closed', [(D, '            if borrow {\n                let d = &mut self.debt[t];\n', '            if true {\n                let d = &mut self.debt[t];\n')], 'stage2_rate'),
 ('IN7', 'C3: no gate (the rate steps from before BORROW opened)', [(D, '            if borrow && d.stepped < borrow_since {\n', '            if false {\n')], 'stage2_rate_gate'),
 ('IN8', 'C3: the steps of the rate are not bounded by rate_steps_max (no vector tells: in rate-catch-up the rate is at a clamp; the figures\' own test, on a rate that still moves)', [(FG, '    for _ in 0..passed.min(p.rateStepsMax) {\n', '    for _ in 0..passed {\n')], 'the_rate_steps_as_the_models_does'),
 ('IN9', 'C3: at the debt limit the rate moves as anywhere else (at the defaults the gain says the same there: the figures\' own test, with a gain of 1%)', [(FG, '    let dev: i128 = if at_limit || noticed {\n', '    let dev: i128 = if noticed {\n')], 'the_rate_steps_as_the_models_does'),
 # ---- payBack (rule 15)
 ('PB1', "rule 15: the sale goes under the position's own break-even (the audit: rule 15)", [(D, '                own: Some(own),\n', '                own: None.or(Some(own)).filter(|_| false),\n')], 'stage2_payback_not_under_break_even'),
 ('PB2', 'rule 15: the sale is not bounded by the band nor by what is lent', [(D, '                bounded: true,\n', '                bounded: false,\n')], 'stage2_payback_outside_and_band'),
 ('PB3', 'rule 15: a sale that sold nothing is refused', [(D, '            // The clock step and the covers stand: they are for others.\n            return Ok(TakeOut {\n                covers,\n                stopped: s.stopped,\n                ..Default::default()\n            });\n', '            return Err(NOTHING);\n')], 'stage2_payback_nothing_sold'),
 ('PB4', 'rule 15: what the sale raised over the debt is not paid back', [(D, '        send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &back);\n', '        let _ = (&me, &back);\n')], 'stage2_payback_part_and_all'),
 ('PB5', "rule 15: payBack's K1 covers its sender's own position", [(D, '        let covers = self.k1_steps(true)?;\n', '        let covers = self.k1_steps(false)?;\n')], 'stage2_payback'),
 ('PB6', 'rule 15: payBack may leave a position under the least position', [(D, '        // What it leaves owing is of size.\n        self.sized(&p)?;\n', '        // What it leaves owing is of size.\n')], 'stage2_'),
 ('PB7', 'rule 15: `stopped` says 0 where the amount was not raised', [(D, '            stopped: if s.raised >= target { 0 } else { s.stopped },\n', '            stopped: 0,\n')], 'stage2_payback_short'),
 # ---- the weakest index, K3 to K5
 ('CV1', 'the weakest index: keyed by what is held of the token owed, not by the collateral (the audit: every owing position is in the index at the model\'s key; the first entry alone agrees here, the tie going the same way)', [(FG, '        (1, rkey(held[0], ds[1]))\n', '        (1, rkey(held[1], ds[1]))\n')], 'stage2_line_weakest_order'),
 ('CV2', 'K3: a cover step always covers the whole debt', [(D, '        let target = self.least_cover(who, t, d, least, to_pot, action.as_ref(), leaving)?;\n', '        let target = d\n            .max(least.min(0))\n            .max(action.map_or(0, |_| 0))\n            .max(leaving.map_or(0, |_| 0));\n')], 'stage2_least_cover_partial'),
 ('CV3', 'K3: a remainder that is not of size is left', [(D, '        Ok(if target < d && !sized { d } else { target })\n', '        let _ = sized;\n        Ok(target)\n')], 'stage2_least_cover'),
 ('CV4', "K4: a cover's sale passes cover_levels_max (the audit: I13)", [(D, '                levels: par.coverLevelsMax,\n', '                levels: u32::MAX,\n')], 'stage2_cover_step_levels'),
 ('CV5', 'K5: no penalty', [(D, '        let due = math::mul_div_floor64(s.sold, par.penaltyPpm as u64, PPM) as u64;\n', '        let due = 0 * math::mul_div_floor64(s.sold, par.penaltyPpm as u64, PPM) as u64;\n')], 'stage2_cover_step_tenth'),
 ('CV6', 'K5: a step made ahead of an action pays its sender the reward', [(D, '        let reward = if to_pot {\n', '        let reward = if to_pot && false {\n')], 'stage2_ahead_borrow'),
 ('CV7', 'K4: a cover does not carry the average', [(D, '            self.clock.slow += moved;\n', '')], 'stage2_cover_step_whole'),
 ('CV8', "K4: what a cover raised over the debt is paid into the SENDER's margin row", [(D, '            let me = margin_row(self.ex, who, id);\n            send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &cover);\n', '            let me = margin_row(self.ex, self.sender, id);\n            send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &cover);\n')], 'stage2_cover_step_whole'),
 ('CV9', "K5: the reward is paid to the covered account's own spot row (the audit: I10)", [(D, '        let to = spot(self.ex, self.sender);\n        let leg = Leg {\n            w: "reward",\n', '        let to = spot(self.ex, who);\n        let leg = Leg {\n            w: "reward",\n')], 'stage2_cover_step_whole'),
 ('CV10', "a cover's trade is not handed to the index service", [(D, '            self.w.index(r);\n        }\n        Ok(Step {\n', '            let _ = r;\n        }\n        Ok(Step {\n')], 'stage2_cover_step_whole'),
 ('CV11', 'event 13 is not said', [(D, '        self.cover_events.push(Event::Covered {\n            market: id,\n            token: tokens[t],\n            sold: s.sold,\n            raised: s.raised,\n            penalty,\n            time: self.now,\n        });\n', '')], 'stage2_cover_step_whole'),
 # ---- K1 with K1a, K1b, K1c; rule 14; the service's rule at K5 and K6
 ('K1', "K1 passes over the sender's own position before its take", [(D, '        let n = self.k1_steps(false)?;\n        Ok(n + self.ahead_of_legs()?)\n', '        let n = self.k1_steps(true)?;\n        Ok(n + self.ahead_of_legs()?)\n')], 'stage2_cover_before_own_margin'),
 ('K2', 'K1b: no cover step ahead of the action that causes it', [(D, '        let (n, ends) = self.k1b()?;\n', '        let (n, ends) = (0, false);\n')], 'stage2_ahead_borrow'),
 ('K3', 'K1a: the legs do not end while somebody is outside', [(D, '        self.hold = self.somebody_outside() || ends;\n', '        self.hold = ends && false;\n')], 'stage2_hold_take_ends'),
 ('K4', 'K1c: the clock step makes no cover step', [(R, '        if due || paid > 0 {\n            self.k1_steps(false)?;\n        }\n', '        let _ = (due, paid);\n')], 'stage2_clock_covers'),
 ('K5', 'K1: more cover steps than covers_per_action', [(D, '        while n.saturating_add(done) < most && self.cover_one(pass_own)? {\n', '        while n.saturating_add(done) < most.max(u32::MAX) && self.cover_one(pass_own)? {\n')], 'stage2_'),
 ('K6', 'K1 does not take turns: quote before base, always (the rule before)', [(D, '        if self.clock.cover_turn == 0 {\n', '        if self.clock.cover_turn == 0 && false {\n')], 'stage2_turn_long_short'),
 ('K6b', "K1's turn is not kept: a step leaves it where it was (the audit: K1's turn)", [(D, '            self.clock.cover_turn = next;\n', '')], 'stage2_turn_long_short'),
 ('K6c', "K1's turn is not said: event 8 says quote, always", [(C, '                    coverTurn: c.cover_turn,\n', '                    coverTurn: 1 | (c.cover_turn & 0),\n')], 'stage2_turn_long_short'),
 ('K6d', 'event 8 is not said by a cover step that only moved the turn', [(D, '        if moved != 0 || self.clock.cover_turn != next {\n            self.clock.slow += moved;\n            self.clock.cover_turn = next;\n            self.w.put_clock(&self.clock);\n            self.stepped = true;\n', '        if moved != 0 || self.clock.cover_turn != next {\n            self.clock.slow += moved;\n            self.clock.cover_turn = next;\n            self.w.put_clock(&self.clock);\n            self.stepped = self.stepped || moved != 0;\n')], 'stage2_'),
 ('K6e', "K1's turn at createMarket is base", [(D, 'pub const FIRST_TURN: u8 = 1;\n', 'pub const FIRST_TURN: u8 = 0;\n')], 'stage2_clock_average'),
 ('K7', 'rule 14: `cover` with nobody to cover is accepted', [(D, '        if n == 0 {\n            return Err("nothing to cover");\n        }\n', '')], 'stage2_cover_step_whole'),
 ('K8', 'rule 14: the steps of the clock step are not counted toward max', [(D, '        let mut n = self.k1_covers;\n        while n < max && self.cover_one(false)? {\n', '        let mut n = 0;\n        while n < max && self.cover_one(false)? {\n')], 'stage2_'),
 ('K9', "the service's rule at K5 and K6: the step is made untried", [(D, '            if seen.step.cannot {\n', '            if seen.step.cannot && false {\n')], 'stage2_hold_cannot_cover'),
 ('K10', 'event 19 is not said', [(R, '            self.w.emit(Event::CoverShort {\n                market: self.m.id,\n                token,\n                short,\n                time: self.now,\n            });\n', '            let _ = (token, short);\n')], 'stage2_hold_cannot_cover'),
 ('K11', "a spot take says only the covers made before its legs, not the clock step's", [(R, '        } else {\n            self.k1_covers\n        };\n', '        } else {\n            l.covers\n        };\n')], 'stage2_'),
 # ---- 9b's second bound; events 7 and 18; S2 with a cover
 ('B11', '9b: a pool leg may pay out what is lent (the audit: I8)', [(R, '        let lent = (above(0), above(1));\n', '        let lent = (0 * above(0), 0 * above(1));\n')], 'stage2_'),
 ('E7a', 'event 7 is not said where only the weakest position changed', [(D, '            if said(&self.debt[t]) != said(&self.debt0[t]) || weak != self.weak0[t] {\n', '            if said(&self.debt[t]) != said(&self.debt0[t]) || (weak != self.weak0[t] && false) {\n')], 'stage2_cover_step_whole'),
 ('E7b', 'event 7 is said for what the division left alone', [(D, '            if said(&self.debt[t]) != said(&self.debt0[t]) || weak != self.weak0[t] {\n', '            if self.debt[t] != self.debt0[t] || weak != self.weak0[t] {\n')], 'stage2_'),
 ('E18', 'event 18 is sent to everybody', [(C, '                stream(\n                    &Audience::of(&[account.value]),\n                    ui::COVERS_FIRST,\n', '                stream(\n                    &Audience::Public,\n                    ui::COVERS_FIRST,\n')], 'stage2_hold_read_answers'),
 ('W3b', "S2: while a cover is being made, ANY account's margin row may be debited", [(R, '    if w.sender() != owner && covered != Some(owner) {\n', '    if w.sender() != owner && covered.is_none() {\n')], 'a_margin_row_is_debited'),
 ('Q14b', '18s: the slice is not cut to the debt limit', [(D, '        if !within {\n            return false;\n        }\n        if self.weak.is_empty() {\n', '        let _ = within;\n        if self.weak.is_empty() {\n')], 'stage2_exit_queue_debt_limit'),
]

# ---- SUB-STAGE 2e (lend orders: C4's lenders' part, C6, W and M3's depth, L1, L2, 6L, 7L, rules 16 and 16b,
# ---- K2 and K2a, rule C, I11, I15; events 9 and 11). Rule 17 is not built (the model has none).
FAULTS_2E = [
 # ---- the figures (service/src/debt.rs), each against the model's and against numbers worked by hand
 ('LF1', "C4: the pool's cut of the interest is forgotten", [(FG, '        .mul(w(PPM - (equity_cut_ppm as u64).min(PPM)))\n', '        .mul(w(PPM - (equity_cut_ppm as u64).min(0)))\n')], 'the_lend_figures'),
 ('LF2', 'C4: LIN over SD pays the lenders more than the whole', [(FG, '    rest.mul(w(lin.min(sd0)))\n', '    rest.mul(w(lin))\n')], 'the_lend_figures'),
 ('LF3', "C6: the pool's part, vlim one too low", [(FG, '    rr - lo\n}\n', '    rr - lo.saturating_sub(1)\n}\n')], 'the_lend_figures'),
 ('LF4', "L2: an order's counted size rounded down", [(FG, '        .div_ceil(w(s.max(1)))\n', '        .div_floor(w(s.max(1)))\n')], 'the_lend_figures'),
 ('LF5', "L1: the gain divided by the generation's shares, not by those that gave no notice", [(FG, '        .div_floor(w(sf))\n', '        .div_floor(w(s))\n')], 'the_lend_figures'),
 ('LF6', "an order's interest: Q63", [(FG, '        .mul(w(gacc.saturating_sub(gacc0)))\n        .shr(64)\n', '        .mul(w(gacc.saturating_sub(gacc0)))\n        .shr(63)\n')], 'the_lend_figures'),
 ('LF7', 'C6: the level AT the edge does not earn (bids)', [(FG, '            rank >= edge\n', '            rank > edge\n')], 'the_lend_figures'),
 ('LF8', 'M3: a bid is reached without the cover factor FF', [(FG, '            w(c).mul(scaled(p)).mul(w(PPM)) >= w(d).mul(w(self.ff)).shl(64)\n', '            w(c).mul(scaled(p)).mul(w(PPM)) >= w(d).mul(w(PPM)).shl(64)\n')], 'the_lend_figures'),
 # ---- C4, the lenders' part
 ('LE1', "C4: OWED is not raised by the lenders' part", [(D, '                    d.owed.checked_add(il),\n', '                    d.owed.checked_add(0),\n')], 'stage2_lend_earn_settle'),
 ('LE2', "C4: the fee pot takes the whole interest, the lenders' part too", [(D, '                    pot.checked_add(i - il),\n', '                    pot.checked_add(i),\n')], 'stage2_lend_earn_settle'),
 ('LE2b', 'C4: A is not raised', [(D, '                    d.a.checked_add(per),\n', '                    d.a.checked_add(per - per),\n')], 'stage2_lend_earn_settle'),
 # ---- C6, who earns
 ('LE3', 'C6 is not run in the clock step', [(R, '        // C6: who earns.\n        self.c6();\n', '        // C6: who earns.\n        if self.now == 0 {\n            self.c6();\n        }\n')], 'stage2_threshold_walk'),
 ('LE4', 'C6: the edge moves the whole way in one clock step (earn_step ignored)', [(LN, '            let step = self.params.earnStep;\n', '            let step = self.params.earnStep.max(1000);\n')], 'stage2_threshold_walk'),
 ('LE5', 'C6: a level is passed without L1', [(LN, '        if let Some(g) = self.w.gen(l.market, l.side, l.rank, l.g) {\n            let i = self.lend_at(&g);\n            self.l1(i);\n', '        if let Some(g) = self.w.gen(l.market, l.side, l.rank, l.g) {\n            let _ = self.lend_at(&g);\n')], 'stage2_threshold_walk'),
 ('LE6', "C6: the threshold from the pool's reserves as they stand, not with what is lent back in", [(LN, '        let rr = self.rr();\n        let kr = w(rr[0]).mul(w(rr[1]));\n        let (mut cum, mut edge) = (0u128, 0);\n', '        let rr = [self.p.x, self.p.y];\n        let kr = w(rr[0]).mul(w(rr[1]));\n        let (mut cum, mut edge) = (0u128, 0);\n')], 'stage2_threshold_walk'),
 ('LE6b', 'C6: the threshold counts no level before the one it looks at (cum stays 0)', [(LN, '            edge = rank;\n            cum += counted as u128;\n', '            edge = rank;\n            cum += counted as u128 * 0;\n')], 'stage2_threshold_walk'),
 ('LE6c', 'C6: inward, the edge jumps to the threshold whatever earn_step leaves', [(LN, '                    Some(l) => l.rank,\n                    None => e_true,\n', '                    Some(_) => e_true,\n                    None => e_true,\n')], 'stage2_threshold_walk'),
 # ---- L1
 ('LE7', 'L1: a generation a trade changed is not settled when the action is done', [(LN, '            if was.is_some() && was != now {\n', '            if was.is_some() && was != now && h.g == u32::MAX {\n')], 'stage2_lend_earn_settle'),
 ('LE63', 'L1: an order joins a generation that is not settled first (it takes what was earned before it)', [(LN, '        let mut row = self.settled(i, row);\n        row.sl = row.sl.checked_add(o.s).ok_or(OVERFLOW)?;\n', '        let mut row = if i == usize::MAX {\n            self.settled(i, row)\n        } else {\n            row\n        };\n        row.sl = row.sl.checked_add(o.s).ok_or(OVERFLOW)?;\n')], 'stage2_lend_earn_settle'),
 ('LE64', 'L1 does not move the snapshot: the same interest is earned again', [(LN, '    row.snap_a = d.a;\n    row\n', '    row.snap_a = row.snap_a.min(d.a);\n    row\n')], 'stage2_lend_earn_settle'),
 ('LE65', 'L1: a level beyond the edge earns', [(LN, '        if found.sl > 0 && fig::not_beyond(h.side, h.rank, d.earn_edge) {\n', '        if found.sl > 0 && (fig::not_beyond(h.side, h.rank, d.earn_edge) || d.earn_edge != 0) {\n')], 'stage2_threshold_walk'),
 ('LE80', 'a quiet action (cancel, claim of an order that is not of kind LEND) at a generation with lend figures does not read what is owed', [(LN, '            self.lend.any = true;\n            self.need_debt();\n', '            self.lend.any = true;\n')], 'stage2_b_lend_level_ordinary_orders'),
 ('LE81', "the first lend order of a market: the action's end does nothing of 2e (no event 9, no event 11, LIN stays)", [(LN, '        self.w.put_lend_gen(l);\n        self.lend.any = true;\n', '        self.w.put_lend_gen(l);\n')], 'stage2_lend_earn_settle'),
 # ---- W and M3's depth
 ('LE8', 'W: the shares under notice are not counted', [(LN, '                walked.push((l.rank, l.g, fig::size_of(l.sl, g.r, g.s)));\n', '                walked.push((l.rank, l.g, fig::size_of(l.sl - l.sn, g.r, g.s)));\n')], 'stage2_notice_whole'),
 ('LE9', "W is read once in an action: neither a level's change nor a lend row's makes it stale", [
     (LN, '        self.w.put_lend_gen(l);\n        self.lend.any = true;\n        self.lend.stale();\n', '        self.w.put_lend_gen(l);\n        self.lend.any = true;\n'),
     (R, '        // W reads the levels: it is read again when it is next asked.\n        self.lend.stale();\n', '        // W reads the levels: it is read again when it is next asked.\n')], 'stage2_b_cancel_all_lend_one_by_one'),
 ('LE9n', "W: the walk is not read again after a LEVEL changed without its lend row (a cover step's or a leg's take from a lend level): the second cover step of an action judges its position with the level at its old size", [(R, '        // W reads the levels: it is read again when it is next asked.\n        self.lend.stale();\n', '        // W reads the levels: it is read again when it is next asked.\n')], 'stage2_b_cover_twice_into_lend_level'),
 ('LE10', "M3: the depth B behind a position is not counted", [(LN, '        self.reached(line, c, d).1\n', '        self.reached(line, c, d).1.min(0)\n')], 'stage2_line_levels'),
 ('LE11', 'M3: every level of W counts, reached or not', [(LN, '            .filter(|(rank, _, _)| line.reaches(c, d, Price::from_rank(*rank)))\n', '            .filter(|(rank, _, _)| *rank != 0 || line.reaches(c, d, Price::from_rank(*rank)))\n')], 'stage2_line_levels'),
 ('LW1', 'the lend index is read worst first', [(C, '        if best_first == (side == crate::math::BID) {\n            levels.rev().take(limit as usize).collect()\n', '        if best_first != (side == crate::math::BID) {\n            levels.rev().take(limit as usize).collect()\n')], 'stage2_threshold_walk'),
 ('LW2', "the lend index's range read forgets its far bound", [(C, '        let levels = index.range((market, side, 1, lo, 0)..=(market, side, 1, hi, u32::MAX));\n', '        let levels = index.range((market, side, 1, lo, 0)..=(market, side, 1, hi.max(u32::MAX), u32::MAX));\n')], 'stage2_threshold_walk'),
 ('LW3', "a trial's walk does not see the lend rows the trial wrote", [(TR, '            .chain(mine)\n', '            .chain(mine.into_iter().take(0))\n')], 'stage2_b_trial_lend_level_settled'),
 ('LE56', 'the lend index holds every lend row, lendable or not', [(L, '                (self.sl > 0) as u8,\n', '                (self.sl > 0 || self.n > 0) as u8,\n')], 'stage2_notice_whole'),
 # ---- 6L
 ('LE12', '6L: a lend order rests while LEND is closed', [(LN, '        if self.open & part::LEND == 0 {\n', '        if self.open & part::LEND == 0 && self.open == u32::MAX {\n')], 'stage2_lend_place_refusals'),
 ('LE13', '6L, I15: a borrower may lend', [(LN, '        if self.pos(self.sender).ds != [0, 0] {\n', '        if self.pos(self.sender).ds != [0, 0] && self.open == u32::MAX {\n')], 'stage2_lend_place_refusals'),
 ('LE14', '6L: no least amount', [(LN, '        if (offered as u128) < least {\n', '        if (offered as u128) < least && least == 0 {\n')], 'stage2_lend_place_refusals'),
 ('LE15', "6L: the least amount is measured on the OTHER token's reserve", [(LN, '        let r = if side == BID { self.p.y } else { self.p.x };\n', '        let r = if side == BID { self.p.x } else { self.p.y };\n')], 'stage2_lend_place_refusals'),
 ('LE16', "6L: the owner's count of lend orders is not raised", [(LN, '        p.lend_orders = p.lend_orders.checked_add(1).ok_or(OVERFLOW)?;\n', '        p.lend_orders = p.lend_orders.checked_add(0).ok_or(OVERFLOW)?;\n')], 'stage2_role_one_at_a_time'),
 ('LE17', "6L: the order's gacc0 is 0, not the generation's gacc", [(LN, '                gacc0: row.gacc,\n', '                gacc0: 0,\n')], 'stage2_lend'),
 ('LE82', '6L: SL is not raised by the order that joins', [(LN, '        row.sl = row.sl.checked_add(o.s).ok_or(OVERFLOW)?;\n        row.n = row.n.checked_add(1).ok_or(OVERFLOW)?;\n', '        row.sl = row.sl.checked_add(0).ok_or(OVERFLOW)?.max(1);\n        row.n = row.n.checked_add(1).ok_or(OVERFLOW)?;\n')], 'stage2_lend_earn_settle'),
 ('LE53', 'rule 6: a kind nobody knows is accepted', [(R, '    if o.kind > lend::KIND_LEND {\n', '    if o.kind > lend::KIND_LEND + 1 {\n')], 'vector_place_refusals'),
 ('LE55', 'rule 20: LEND opens without BORROW', [(TW, '        || (has(part::LEND) && !has(part::BORROW))\n', '        || (has(part::LEND) && !has(part::BORROW) && has(part::MARGIN))\n')], 'lend_opens_only_with_borrow'),
 # ---- 9m and I15
 ('LE18', '9m: a lender borrows (I15)', [(R, '                if p.lend_orders > 0 {\n                    return Err(self.lender_text());\n', '                if p.lend_orders > 1000 {\n                    return Err(self.lender_text());\n')], 'stage2_role_one_at_a_time'),
 ('LE19', "9m: `claim filled lend orders first` is never said", [(LN, '        "claim filled lend orders first"\n', '        "lender cannot borrow"\n')], 'stage2_role_filled_lender'),
 ('LE19b', '9m: a lender whose order rests in an open generation is told to claim', [(LN, '                return "lender cannot borrow";\n', '                return "claim filled lend orders first";\n')], 'stage2_role_one_at_a_time'),
 # ---- L2 and 7L
 ('LE20', '7L: a lend order that is not free leaves by `cancel`', [(LN, '        if !self.free(o) {\n            return Err("notice needed");\n', '        if !self.free(o) && o.id == 0 {\n            return Err("notice needed");\n')], 'stage2_lend_leave_free'),
 ('LE21', '7L: L2 is read BEFORE K1 (from the state the covers have not changed yet)', [(LN, '        self.k1_steps(false)?;\n        if !self.free(o) {\n            return Err("notice needed");\n', '        let free = self.free(o);\n        self.k1_steps(false)?;\n        if !free {\n            return Err("notice needed");\n')], 'stage2_lend_leave_after_covers'),
 ('LE21b', 'L2: an order whose notice has ended is not free', [(LN, '        if lo.notice_ends != 0 && self.clock.time >= lo.notice_ends {\n            return true;\n', '        if lo.notice_ends != 0 && self.clock.time >= lo.notice_ends && lo.sl == 0 {\n            return true;\n')], 'stage2_notice_leave_waits'),
 ('LE21c', 'L2: an order is free while anybody owes its token only if nobody does (the weakest is not looked at)', [(LN, '        self.inside_without(&Position::of(Some(weak)), o, lo.sl)\n    }\n', '        self.inside_without(&Position::of(Some(weak)), o, lo.sl) && lo.sl == 0\n    }\n')], 'stage2_lend_leave_free'),
 ('LE21d', "L2: the order's counted size is not taken out of B (every lend order is free while the weakest is inside)", [(LN, '        line.inside(c, d, b.saturating_sub(mine))\n', '        line.inside(c, d, b.saturating_sub(mine.min(0)))\n')], 'stage2_lend_leave_free'),
 ('LE21e', 'L2: an order of a closed generation is not free', [(LN, '        if self.debt[t].sd == 0 || !open {\n            return true;\n', '        if self.debt[t].sd == 0 {\n            return true;\n')], 'stage2_b_lend_closed_generation_leaves'),
 ('LE22', 'K1a: an order of kind LEND leaves while somebody is outside (a lendable order is held by rule C too: K1a alone holds one that is no longer lendable)', [(LN, '            Some(weak) => !self.inside(&Position::of(Some(weak))),\n', '            Some(weak) => weak.account.value == 0 && !self.inside(&Position::of(Some(weak))),\n')], 'stage2_b_lend_kind_held_after_leaving'),
 ('LE22c', 'K1a: a lend order of a CLOSED generation is held while somebody is outside', [(LN, '        if !open {\n            return false;\n        }\n        match self.weakest(fig::lent_token(o.side), false) {\n', '        if !open && o.id == 0 {\n            return false;\n        }\n        match self.weakest(fig::lent_token(o.side), false) {\n')], 'stage2_b_lend_closed_generation_leaves'),
 ('LE23', "rule C: the covers a leaving causes are not made (the order leaves at once)", [(LN, '        let t = fig::lent_token(o.side);\n        let most = self.params.coversPerAction;\n', '        let t = fig::lent_token(o.side);\n        let most = self.params.coversPerAction;\n        if lo.sl > 0 {\n            return Ok(true);\n        }\n')], 'stage2_notice_leave_waits'),
 ('LE24', "rule C: with no cover step left the order leaves all the same", [(LN, '            if self.k1_covers >= most {\n                return Ok(false);\n', '            if self.k1_covers >= most {\n                return Ok(true);\n')], 'stage2_hold_take_out'),
 ('LE24b', "rule C: the covers a leaving causes are not counted in the action's cover steps", [(LN, '            if !covered {\n                return Ok(false);\n            }\n            self.k1_covers += 1;\n', '            if !covered {\n                return Ok(false);\n            }\n            self.k1_covers += 0;\n')], 'stage2_hold_take_out'),
 ('LE25', '7L: event 18 is not said for a `cancel` that leaves the order', [(LN, '            self.stays(3, o.id);\n', '            let _ = o.id;\n')], 'stage2_hold_take_out'),
 ('LE25b', "16b: event 18 says `cancel`'s number for an `endNotice`", [(LN, '            self.stays(5, o.id);\n', '            self.stays(3, o.id);\n')], 'stage2_hold_take_out'),
 ('LE50', "rule C: the cover's trial does not look at the position WITHOUT the leaving order", [(D, '                    && leaving.is_none_or(|(o, sl)| end.inside_without(&after, o, sl)));\n', '                    && leaving.is_none_or(|(o, sl)| end.inside_without(&after, o, sl.min(0))));\n')], 'stage2_notice_leave_waits'),
 ('LE51', "rule C: a cover made ahead of a leaving pays a reward", [(D, '        let to_pot = !matches!(ahead, Ahead::No);\n', '        let to_pot = matches!(ahead, Ahead::Legs);\n')], 'stage2_notice_leave_waits'),
 ('LE26', '7L: the interest is paid in two transfers', [(LN, '        pay_person(self.w, token, &from, o.owner, interest, &leg);\n', '        pay_person(self.w, token, &from, o.owner, interest - interest / 2, &leg);\n        pay_person(self.w, token, &from, o.owner, interest / 2, &leg);\n')], 'stage2_bounds_lend_order'),
 ('LE27', '7L: the interest an order took is not counted (a second claim pays it again)', [(LN, '        pay_person(self.w, token, &from, o.owner, interest, &leg);\n        let mut lo = self.lo(o).ok_or("fault: lend order")?;\n        lo.itaken = add(lo.itaken, interest)?;\n', '        pay_person(self.w, token, &from, o.owner, interest, &leg);\n        let mut lo = self.lo(o).ok_or("fault: lend order")?;\n        lo.itaken = add(lo.itaken, 0)?;\n')], 'stage2_lend_earn_settle'),
 ('LE28', '7L: OWED does not fall by the interest paid', [(LN, '        self.put_lo(o, lo);\n        let d = &mut self.debt[t];\n        d.owed = d.owed.checked_sub(interest).ok_or("fault: owed")?;\n        Ok(())\n', '        self.put_lo(o, lo);\n        let d = &mut self.debt[t];\n        d.owed = d.owed.checked_sub(interest / u64::MAX).ok_or("fault: owed")?;\n        Ok(())\n')], 'stage2_lend_earn_settle'),
 ('LE29', '7L: the interest is paid BEFORE what stage 1 pays', [(LN, '        let interest = self.interest_now(o)?;\n        self.remove(o.clone())?;\n        self.leave_interest(o, interest)?;\n', '        let interest = self.interest_now(o)?;\n        self.leave_interest(o, interest)?;\n        self.remove(o.clone())?;\n')], 'stage2_lend'),
 ('LE47', '7L: `claim` of a lend order with interest alone says `nothing done`', [(LN, '            Err(text) if text == NOTHING && interest > 0 => (false, false),\n', '            Err(text) if text == NOTHING && interest > u64::MAX / 2 => (false, false),\n')], 'stage2_b_notice_earns_nothing_beside_earning'),
 ('LE48', '7L: `cancel` and `claim` of a lend order make no clock step', [(R, '    let mut act = if lend {\n        Act::new(w, market)?\n', '    let mut act = if lend && market == 0 {\n        Act::new(w, market)?\n')], 'stage2_lend_earn_settle'),
 ('LE38', "a lend order went: its owner's count does not fall", [(LN, '            p.lend_orders = p.lend_orders.saturating_sub(1);\n            self.put_pos(o.owner, p);\n        }\n        self.w.del_lend_order(&lo);\n', '            p.lend_orders = p.lend_orders.saturating_sub(0);\n            self.put_pos(o.owner, p);\n        }\n        self.w.del_lend_order(&lo);\n')], 'stage2_lend_leave_free'),
 ('LE67', "a lend order went: its lend figures stay", [(LN, '        self.w.del_lend_order(&lo);\n', '        let _ = &lo;\n')], 'stage2_lend_leave_free'),
 ('LE69', "a lend order went: its generation's count of lend orders does not fall", [(LN, '            row.n = row.n.checked_sub(1).ok_or("fault: lend")?;\n', '            row.n = row.n.checked_sub(0).ok_or("fault: lend")?;\n')], 'stage2_lend_leave_free'),
 ('LE70', "a lend order went: its shares stay in SL", [(LN, '                row.sl = row.sl.checked_sub(lo.sl).ok_or("fault: lend")?;\n                if lo.notice_ends != 0 {\n', '                row.sl = row.sl.checked_sub(0).ok_or("fault: lend")?;\n                if lo.notice_ends != 0 {\n')], 'stage2_notice_end_fixed'),
 ('LE71', "a lend order under notice went: its shares stay in SN", [(LN, '                    row.sn = row.sn.saturating_sub(lo.sl);\n', '                    row.sn = row.sn.saturating_sub(0);\n')], 'stage2_notice_end_fixed'),
 ('LE73', "event 11 of an order that went says it is still lendable", [(LN, '            if h.gone {\n                last.sl = 0;\n', '            if h.gone && h.id == 0 {\n                last.sl = 0;\n')], 'stage2_lend_leave_free'),
 # ---- 7b with 7L
 ('LE45', '7b: `cancelAll` takes a lend order that is not free', [(LN, '                if !self.free(o) {\n                    continue;\n', '                if !self.free(o) && o.id == 0 {\n                    continue;\n')], 'stage2_lend_leave_free'),
 ('LE46', '7b: `cancelAll` of a sender with a lend order makes no clock step', [(R, '    if lends {\n        act.clock_step()?;\n', '    if lends && market == 0 {\n        act.clock_step()?;\n')], 'stage2_lend_leave_free'),
 ('LE45b', "7b: event 18 says `cancel`'s number for a `cancelAll`", [(LN, '                    self.stays(4, o.id);\n', '                    self.stays(3, o.id);\n')], 'stage2_b_cancel_all_lend_stays'),
 ('LE45c', '7b: a `cancelAll` that only left a lend order where it is says `nothing done`', [(LN, '        if done == 0 && stayed == 0 && !more {\n', '        if done == 0 && stayed < usize::MAX && !more {\n')], 'stage2_b_cancel_all_lend_stays'),
 ('LE45d', '7b: `cancelAll` of a sender with a lend order does not run K1 first', [(LN, '        if lends {\n            self.k1_steps(false)?;\n', '        if lends && mine.is_empty() {\n            self.k1_steps(false)?;\n')], 'stage2_b_cancel_all_lend_stays'),
 ('LE45e', "7b: `cancelAll` takes a lend order whose notice has ended without the covers its leaving causes", [(LN, '                if self.held(o) || (self.notice_ended(o) && !self.covers_before_leaving(o)?) {\n                    self.stays(4, o.id);\n', '                if self.held(o) {\n                    self.stays(4, o.id);\n')], 'stage2_b_cancel_all_lend_stays'),
 ('LE83', "a quiet action's event 7 says the block's time, not the market's clock's", [(D, '                    weak,\n                    self.clock.time,\n', '                    weak,\n                    self.now,\n')], 'stage2_b_lend_level_ordinary_orders'),
 # ---- rules 16 and 16b
 ('LE30', '16: an order under notice goes on earning', [(LN, '        let accrued = if lo.notice_ends == 0 {\n', '        let accrued = if lo.notice_ends == 0 || lo.sl > 0 {\n')], 'stage2_b_notice_earns_nothing_beside_earning'),
 ('LE31', '16: what the order earned before its notice is dropped', [(LN, '            .saturating_add(fixed)\n', '            .saturating_add(fixed / u128::MAX)\n')], 'stage2_notice'),
 ('LE32', "16: the generation's SN is not raised", [(LN, '        row.sn = row.sn.checked_add(lo.sl).ok_or(OVERFLOW)?;\n', '        row.sn = row.sn.checked_add(0).ok_or(OVERFLOW)?;\n')], 'stage2_notice_whole'),
 ('LE33', "16: the token's notice_until does not follow", [(LN, '        d.notice_until = d.notice_until.max(ends);\n', '        d.notice_until = d.notice_until.max(0);\n')], 'stage2_notice_end_fixed'),
 ('LE33b', '16: the notice ends at once', [(LN, '            .checked_add(self.params.noticeSecs)\n', '            .checked_add(self.params.noticeSecs / u32::MAX)\n')], 'stage2_notice_end_fixed'),
 ('LE34', '16: notice is taken for an order that is free', [(LN, '        if self.free(o) {\n            return Err("not needed");\n', '        if self.free(o) && o.id == 0 {\n            return Err("not needed");\n')], 'stage2_notice_whole'),
 ('LE34b', '16: a second notice is taken', [(LN, '    if lo.notice_ends != 0 {\n        return Err("notice given");\n', '    if lo.notice_ends != 0 && lo.sl == 0 {\n        return Err("notice given");\n')], 'stage2_notice_whole'),
 ('LE34c', '16: notice by somebody else', [(LN, '    let o = w.order(order).ok_or("no order")?;\n    if o.owner != w.sender() {\n        return Err("not owner");\n    }\n    let lo = match w.lend_order(order) {\n', '    let o = w.order(order).ok_or("no order")?;\n    if o.owner != w.sender() && o.id == 0 {\n        return Err("not owner");\n    }\n    let lo = match w.lend_order(order) {\n')], 'stage2_notice_whole'),
 ('LE35', '16b: `endNotice` before the notice has ended', [(LN, '    if w.now() < lo.notice_ends {\n        return Err("no notice");\n', '    if w.now() < lo.notice_ends && lo.sl == 0 {\n        return Err("no notice");\n')], 'stage2_notice'),
 ('LE36', "16b: the owner's count of lend orders does not fall", [(LN, '        self.put_lo(o, lo);\n        let mut p = self.pos(o.owner);\n        p.lend_orders = p.lend_orders.saturating_sub(1);\n', '        self.put_lo(o, lo);\n        let mut p = self.pos(o.owner);\n        p.lend_orders = p.lend_orders.saturating_sub(0);\n')], 'stage2_notice'),
 ('LE37', "16b: the order's shares stay in SN", [(LN, '            row.sl = row.sl.checked_sub(lo.sl).ok_or("fault: lend")?;\n            row.sn = row.sn.saturating_sub(lo.sl);\n', '            row.sl = row.sl.checked_sub(lo.sl).ok_or("fault: lend")?;\n            row.sn = row.sn.saturating_sub(0);\n')], 'stage2_notice'),
 ('LE37b', '16b: the order stays lendable', [(LN, '        lo.sl = 0;\n        lo.notice_ends = 0;\n        self.put_lo(o, lo);\n', '        lo.notice_ends = 0;\n        self.put_lo(o, lo);\n')], 'stage2_notice'),
 ('LE37c', '16b: K1 is not run first', [(LN, '        self.k1_steps(false)?;\n        if self.held(o) || !self.covers_before_leaving(o)? {\n', '        if self.held(o) || !self.covers_before_leaving(o)? {\n')], 'stage2_hold_take_out'),
 # ---- K2 and K2a
 ('LE39', "K2: a trade takes what the weakest position needs of a lend level", [(LN, '        if !k.line.inside(k.c, k.d, less) {\n            return true;\n', '        if !k.line.inside(k.c, k.d, less) && k.c == u64::MAX {\n            return true;\n')], 'stage2_cover_before'),
 ('LE39b', "K2: the cut of a level's counted size rounded to nothing", [(LN, '        let less = k.b.saturating_sub(cut);\n', '        let less = k.b.saturating_sub(cut.min(1));\n')], 'stage2_cover_before'),
 ('LE40', 'K2a: the legs take a lend level while the weakest was outside when they began', [(LN, '        if k.backlog\n            && self\n', '        if k.backlog\n            && k.c == u64::MAX\n            && self\n')], 'stage2_payback_lend_level_held'),
 ('LE40b', "K2 does not hold `payBack`'s bounded sale", [(D, '            if o.bounded && self.k2_ends(&g, delivers) {\n', '            if o.bounded && delivers == 0 && self.k2_ends(&g, delivers) {\n')], 'stage2_payback_lend_level_held'),
 # ---- when the action is done: closed generations, LIN, the rows, events 9 and 11
 ('LE41', 'a generation that closed keeps its SL and its place in the lend index', [(LN, '            if now.is_none() && row.sl > 0 {\n', '            if now.is_none() && row.sl > 0 && row.n == 0 {\n')], 'stage2_role_filled_lender'),
 ('LE42', 'I11: LIN does not follow what a generation earns on', [(LN, '                .and_then(|lin| lin.checked_add(size1))\n', '                .and_then(|lin| lin.checked_add(size0))\n')], 'stage2_lend_earn_settle'),
 ('LE42b', 'I11: LIN counts the shares under notice', [(LN, '                    fig::size_of(row.sl.saturating_sub(row.sn), g.r, g.s)\n', '                    fig::size_of(row.sl, g.r, g.s)\n')], 'stage2_notice_whole'),
 ('LE43', 'a lend row outlives its last lend order', [(LN, '            let last = if row.n == 0 {\n', '            let last = if row.n == 0 && row.g == u32::MAX {\n')], 'stage2_lend_leave_free'),
 ('LE68', 'a lend row is removed while a lend order rests in it', [(LN, '            let last = if row.n == 0 {\n', '            let last = if row.n == 0 || row.sl == 0 {\n')], 'stage2_notice'),
 ('LE44', 'event 11 is sent to everybody', [(C, '                stream(\n                    &Audience::of(&[account.value]),\n                    ui::LEND_ORDER_CHANGED,\n', '                stream(\n                    &Audience::Public,\n                    ui::LEND_ORDER_CHANGED,\n')], 'stage2_lend_earn_settle'),
 ('LE58', 'event 9 is said before the levels (event 2)', [(R, '        for g in core::mem::take(&mut self.levels) {\n            self.w.emit(Event::LevelChanged(g));\n        }\n        // 9, after the levels.\n        for e in core::mem::take(&mut self.lend.said9) {\n            self.w.emit(e);\n        }\n', '        for e in core::mem::take(&mut self.lend.said9) {\n            self.w.emit(e);\n        }\n        for g in core::mem::take(&mut self.levels) {\n            self.w.emit(Event::LevelChanged(g));\n        }\n')], 'stage2_lend_earn_settle'),
 ('LE74', 'events 9 of an action are said furthest generation first', [(LN, '        gens.sort_by_key(|h| (h.side, h.rank, h.g));\n', '        gens.sort_by_key(|h| core::cmp::Reverse((h.side, h.rank, h.g)));\n')], 'stage2_bounds_lend_order'),
 # ---- the query service
 ('LE54', 'the query service says POST_ONLY for an order of kind LEND', [(Q, '            _ => OrderKind::Lend,\n', '            _ => OrderKind::PostOnly,\n')], 'stage2_lend_leave_after_covers'),
]

# ---- RULE 4c UNDER STAGE 2 (`enterInProportion`: its clock step and its covers first, the figure from the rows
# ---- they leave, the entry with no cover of its own, the guard on the entry alone, 4n). Stage 1's faults of the
# ---- rule (the figure, the order of its refusals, the guard) are stage 1's and are not here.
FAULTS_4C = [
 ('EP1', "rule 4c: the figure is read BEFORE the action's clock step and covers (the hour's interest is in the pot when the entry is made, and not in the figure)", [(R, '    // (ii) The clock step, then K1.\n    act.clock_step()?;\n    act.k1_steps(false)?;\n    // (iii) The figure, from the rows they left.\n    let other = proportion(&act.m, &act.p, token, amount)?;\n', '    // (iii) The figure, from the rows they left.\n    let other = proportion(&act.m, &act.p, token, amount)?;\n    // (ii) The clock step, then K1.\n    act.clock_step()?;\n    act.k1_steps(false)?;\n')], 'stage2_proportion_enter_clock_long'),
 ('EP1u', 'the same, against the world that writes down what it is asked (`overflow` comes before the clock is asked for)', [(R, '    // (ii) The clock step, then K1.\n    act.clock_step()?;\n    act.k1_steps(false)?;\n    // (iii) The figure, from the rows they left.\n    let other = proportion(&act.m, &act.p, token, amount)?;\n', '    // (iii) The figure, from the rows they left.\n    let other = proportion(&act.m, &act.p, token, amount)?;\n    // (ii) The clock step, then K1.\n    act.clock_step()?;\n    act.k1_steps(false)?;\n')], 'the_entry_asks_for_its_clock_and_covers_before_its_figure'),
 ('EP2', "rule 4c: the clock step alone, no K1 before the figure (the model's EnterNoCovers)", [(R, '    act.clock_step()?;\n    act.k1_steps(false)?;\n', '    act.clock_step()?;\n')], 'stage2_proportion_enter_crowd'),
 ('EP2u', 'the same, against the world that writes down what it is asked (nobody looks for the weakest after the clock step)', [(R, '    act.clock_step()?;\n    act.k1_steps(false)?;\n', '    act.clock_step()?;\n')], 'the_entry_asks_for_its_clock_and_covers_before_its_figure'),
 ('EP3', "rule 4c: the guard `fault: leg` reads the whole action, so a cover step's trade trips it", [(R, '            || out.levels != 0\n            || self.tape.is_some()\n        {\n            return Err(LEG);\n', '            || out.levels != 0\n            || self.tape.is_some()\n            || !self.cover_events.is_empty()\n        {\n            return Err(LEG);\n')], 'stage2_proportion_enter_crowd'),
 ('EP4', "rule 4c: the result counts the action's cover steps as the entry's levels", [(R, '            return Err(LEG);\n        }\n        out.returned = (0, 0);\n', '            return Err(LEG);\n        }\n        out.levels = self.k1_covers;\n        out.returned = (0, 0);\n')], 'stage2_proportion_enter_crowd'),
 ('EP5', 'rule 4c: an entry in proportion does not net against the exit queue (4n)', [(R, '        // as the entry left them. No transfer.\n        self.slice(Some(sh))?;\n', '        // as the entry left them. No transfer.\n        if !self.alone {\n            self.slice(Some(sh))?;\n        }\n')], 'stage2_proportion_enter_netted'),
 ('EP6', "rule 4c: the refusals that read no figure come after the clock step and the covers (stage 2 is read before `not this market's token` and `zero amount`)", [(R, '    match proportion(&act.m, &act.p, token, amount) {\n        Err(text) if text != OVERFLOW => return Err(text),\n        _ => {}\n    }\n', '')], 'the_entry_asks_for_its_clock_and_covers_before_its_figure'),
 ('EP7', "rule 4c: the entry makes the covers of rule 9's legs before it (a second K1, then K1b, K2 and K1a's test)", [(R, '        if let Some(sells) = selling.filter(|_| !self.alone) {\n            if self.ahead_of_legs()? > 0 {\n', '        if let Some(sells) = selling {\n            if self.before_legs()? > 0 {\n')], 'stage2_b_proportion_enter_outside_left'),
 ('EP8', "rule 4c: the figure is of the pool's row at the token service (under stage 2 less what is lent, plus what the lenders are owed)", [(R, '    // (iii) The figure, from the rows they left.\n    let other = proportion(&act.m, &act.p, token, amount)?;\n', '    // (iii) The figure, from the rows they left.\n    let mut seen = act.p.clone();\n    let row = pool_row(act.ex, market);\n    seen.x = act.w.look(act.m.base, &row).amount - seen.fx;\n    seen.y = act.w.look(act.m.quote, &row).amount - seen.fy;\n    let other = proportion(&act.m, &seen, token, amount)?;\n')], 'stage2_proportion_enter_clock_long'),
 ('EP9', 'rule 4c: `too much` is never said (`atMost` is not read)', [(R, '    if other > at_most {\n        return Err(TOO_MUCH);\n    }\n', '    if other > at_most && other == 0 {\n        return Err(TOO_MUCH);\n    }\n')], 'stage2_proportion_enter_band_edge'),
]

# ---- RULE 4 UNDER STAGE 2, ONE RULE FOR BOTH ENTRIES (the model's c1e73b6d7c: `enterPool` makes its clock step
# ---- and K1 first, whatever its amounts; whether it converts is read after them; a conversion makes K1b, K2
# ---- and K1a's test and no second K1).
FAULTS_4 = [
 ('EN1', "rule 4: K1 only before a conversion's legs, the rule before the model's c1e73b6d7c (an entry of two amounts exactly in proportion covers nobody; the model's EnterPoolNoCovers)", [(R, '    act.k1_steps(false)?;\n    if base == 0 && quote == 0 {\n', '    if base == 0 && quote == 0 {\n'), (R, '            if self.ahead_of_legs()? > 0 {\n', '            if self.before_legs()? > 0 {\n')], 'stage2_cover_before_enter_exact'),
 ('EN2', 'rule 4: `enterPool` makes no K1 at all (the clock step alone; K1b and K1a before a conversion stay)', [(R, '    act.k1_steps(false)?;\n    if base == 0 && quote == 0 {\n', '    if base == 0 && quote == 0 {\n')], 'stage2_cover_before_enter_exact'),
 ('EN3', "rule 4: a second K1 before the conversion's legs (K1 made after the clock step AND before the legs)", [(R, '            if self.ahead_of_legs()? > 0 {\n', '            if self.before_legs()? > 0 {\n')], 'stage2_b_enter_pool_outside_left'),
 ('EN4', "rule 4: K1a does not end the conversion's legs while somebody is still outside after the entry's covers", [(R, '        if let Some(selling) = selling.filter(|_| !self.hold) {\n', '        if let Some(selling) = selling {\n')], 'stage2_cover_before_enter_exact_crowd'),
 ('EN5', "rule 4: a TRIAL of the entry's legs (K1b) makes K1 too", [(R, '    act.k1_steps(false)?;\n    if base == 0 && quote == 0 {\n', '    act.trial = false;\n    act.k1_steps(false)?;\n    act.trial = trial;\n    if base == 0 && quote == 0 {\n')], 'stage2_b_enter_pool_outside_left'),
]

# ---- RULE 7b's BOUND AND ANSWER, K2a BY LENDABLE SHARES, `pool is lent out` REACHED (the model's d54388dc04,
# ---- its notes 13 to 15): `cancelAll` examines the first 64 of the sender's orders of the market, reads one
# ---- row more, and answers { cancelled, more }; K2a goes by `SL > 0`; both tests of the POOL row stay.
FAULTS_7B = [
 ('CB1', "7b: `cancelAll` reads on past the 64 it examines: all the sender's orders of the market, as before (the model's CancelAllReadsOn)", [(R, '            .orders_of(self.sender, self.id(), math::CANCEL_ALL_EXAMINED + 1);\n        let beyond = mine.len() > math::CANCEL_ALL_EXAMINED;\n        mine.truncate(math::CANCEL_ALL_EXAMINED);\n', '            .orders_of(self.sender, self.id(), usize::MAX);\n        let beyond = false;\n')], 'stage2_lend_leave_bound'),
 ('CB2', "7b: `cancelAll` asks the index for EVERY order of the sender's in the market and keeps 65 (every answer is the same; the read is bounded by nothing)", [(R, '            .orders_of(self.sender, self.id(), math::CANCEL_ALL_EXAMINED + 1);\n', '            .orders_of(self.sender, self.id(), usize::MAX);\n        mine.truncate(math::CANCEL_ALL_EXAMINED + 1);\n')], 'cancel_all_asks_for_sixty_four_orders_and_one'),
 ('CB3', '7b: it examines 65 of the orders', [(M, 'pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX;\n', 'pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX + 1;\n')], 'stage2_lend_leave_bound'),
 ('CB3b', '7b: it examines 63 of the orders', [(M, 'pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX;\n', 'pub const CANCEL_ALL_EXAMINED: usize = 2 * CANCEL_ALL_MAX - 1;\n')], 'stage2_lend_leave_bound'),
 ('CB4', '7b: `more` forgets the order beyond the 64 examined', [(LN, '        let more = beyond || left;\n', '        let more = left;\n')], 'stage2_lend_leave_bound'),
 ('CB5', '7b: `more` forgets the examined order that the limit of 32 left unjudged', [(LN, '        let more = beyond || left;\n', '        let more = beyond;\n')], 'vector_cancel_all'),
 ('CB6', '7b: `nothing done` although an order lies beyond those examined (`{0, true}` is an accepted answer)', [(LN, '        if done == 0 && stayed == 0 && !more {\n', '        if done == 0 && stayed == 0 {\n')], 'stage2_lend_leave_bound'),
 ('CB7', "7b: the clock step and K1 are decided by a search of ALL the sender's orders of the market, not among the 64 examined", [(R, '    let lends = mine.iter().any(|o| o.kind == lend::KIND_LEND);\n    if lends {\n        act.clock_step()?;\n', '    let lends = act\n        .w\n        .orders_of(act.sender, act.id(), usize::MAX)\n        .iter()\n        .any(|o| o.kind == lend::KIND_LEND);\n    if lends {\n        act.clock_step()?;\n')], 'stage2_lend_leave_bound'),
 ('CB8', '7b: a lend order passed over (not free) makes `more` true: `more` read as "orders of his remain"', [(LN, '                if !self.free(o) {\n                    continue;\n', '                if !self.free(o) {\n                    left = true;\n                    continue;\n')], 'stage2_lend_leave_free'),
 ('CB9', '7b: `cancelAll` cancels 33', [(LN, '            if done >= math::CANCEL_ALL_MAX {\n', '            if done > math::CANCEL_ALL_MAX {\n')], 'vector_cancel_all'),
 ('KA1', "K2a by the generation's lend ROW and not by its lendable shares, the reading before the model's d54388dc04 (a repayment's sale ends before a level whose lend orders are all no longer lendable; the model's K2aByRow)", [(LN, '                .is_some_and(|l| l.sl > 0)\n        {\n            return true;\n', '                .is_some()\n        {\n            return true;\n')], 'stage2_payback_lend_level_ended'),
 ('PO1', "7L: a lend order's interest is paid without asking the POOL row (the model's InterestPoolUnchecked: `pool is lent out` lost for a `claim` that would do nothing else; since the due figure the row is asked in one place, `row_pays`, for `claim`, `cancel` and `cancelAll`)", [(LN, '        self.w.look(token, &at).amount >= interest\n', '        self.w.look(token, &at).amount >= interest || interest > 0\n')], 'stage2_lend_earn_pool_lent_out'),
 ('PO2', "18b: `claimExit` pays without asking the POOL row (`pool is lent out` lost; the model's ExitPoolUnchecked)", [(QU, '            if self.w.look(token, &pool).amount < pays[t] {\n', '            if self.w.look(token, &pool).amount < pays[t] && pays[t] == 0 {\n')], 'stage2_exit_claim_pool_lent_out'),
]

# ---- THE DUE FIGURE (rule 24, I19), THE BORROW'S ROW TEST (9m step 3), `claimDue` (the model's c17d453704,
# ---- its notes 18 to 22): what the POOL row cannot pay is owed as a figure and no action is stopped for it.
# ---- The model's eleven plants of the family `due` and where each is here: DueCancelRefused DU1,
# ---- ClaimRefusedWhole DU2, DueInterestDropped DU3, DueOwedKept DU4, DuePaidInPart DU5, DueClaimUnasked DU6,
# ---- DueRowRemoved DU7, ExcessUntested DU8 and DU8v, ExcessDropped DU9, ExcessOwedHeld DU10,
# ---- BorrowRowUnasked DU11. The rest are the service's own (the read count, the events, I19's two halves,
# ---- the order that stays, the upgrade).
# ---- NO TWIN: RowAlarmOff (the service has no alarm of its own: a transfer the row cannot pay aborts in the
# ---- token service's words, and the driver is red wherever a vector expects success or a text of `ex`).
# ---- NO REACHABLE STATE (not planted, not counted; the model holds each by a test on a typed state):
# ---- C4c's whole-or-nothing (ClockFigureUnchecked, InterestHalfCharged: a figure within one interest of
# ---- its type), K4's kept excess (ExcessFitUnasked, ExcessKeptDropped: `DUE` within one excess of 2^64), a
# ---- trial of K3's search whose step fails. REACHABLE AND NOT PLAYED: one token of `claimDue` paid while the
# ---- other waits (a lender on both sides); held by a unit test on a state written by hand (DU12b).
FAULTS_DUE = [
 ('DU1', "rule 24: a lend order that leaves with interest the POOL row does not hold is refused `pool is lent out` (the model's DueCancelRefused)", [(LN, '            return self.pay_interest(o, interest);\n        }\n        self.owe_interest(o, interest)\n', '            return self.pay_interest(o, interest);\n        }\n        Err(LENT_OUT)\n')], 'stage2_due_lender_leaves'),
 ('DU2', "rule 24: `claim` of a lend order whose interest the POOL row does not hold is refused whole, stage 1's part with it (the model's ClaimRefusedWhole)", [(LN, '        let pays = self.row_pays(&o, interest);\n', '        let pays = self.row_pays(&o, interest);\n        if !pays {\n            return Err(LENT_OUT);\n        }\n')], 'stage2_due_claim_filled'),
 ('DU2b', 'rule 24: the interest of a lend order that STAYS after its `claim` is moved to the due figure (it stays on the order)', [(LN, '        } else if removed {\n            self.owe_interest(&o, interest)?;\n', '        } else {\n            self.owe_interest(&o, interest)?;\n')], 'stage2_due_claim_filled'),
 ('DU3', "rule 24: the interest the row does not hold is dropped: neither `DUE` nor the owner's figure rises (the model's DueInterestDropped)", [(LN, '        d.due = add(d.due, interest)?;\n        let mut p = self.pos(o.owner);\n        p.due[t] = add(p.due[t], interest)?;\n', '        d.due = add(d.due, 0)?;\n        let mut p = self.pos(o.owner);\n        p.due[t] = add(p.due[t], 0)?;\n')], 'stage2_due_lender_leaves'),
 ('DU3b', "I19: the owner's figure rises and `DUE` does not", [(LN, '        d.due = add(d.due, interest)?;\n', '        d.due = add(d.due, 0)?;\n')], 'stage2_due_lender_leaves'),
 ('DU4', "rule 24: `OWED` does not fall by the interest that became due: it is counted twice (I1'; the model's DueOwedKept)", [(LN, '        d.owed = d.owed.checked_sub(interest).ok_or("fault: owed")?;\n        d.due = add(d.due, interest)?;\n', '        d.due = add(d.due, interest)?;\n')], 'stage2_due_lender_leaves'),
 ('DU5', "rule 24: `claimDue` pays the part of a figure the POOL row holds and leaves the rest due (the model's DuePaidInPart)", [(D, '            let due = p.due[t];\n            if due == 0 || self.w.look(token, &pool).amount < due {\n                continue;\n            }\n            let d = &mut self.debt[t];\n            d.due = d.due.checked_sub(due).ok_or("fault: pool due")?;\n            p.due[t] = 0;\n', '            let due = p.due[t].min(self.w.look(token, &pool).amount);\n            if due == 0 {\n                continue;\n            }\n            let d = &mut self.debt[t];\n            d.due = d.due.checked_sub(due).ok_or("fault: pool due")?;\n            p.due[t] -= due;\n')], 'stage2_due_lender_leaves'),
 ('DU6', "rule 24: `claimDue` pays without asking the POOL row (`pool is lent out` lost: the transfer is the token service's to refuse; the model's DueClaimUnasked)", [(D, '            if due == 0 || self.w.look(token, &pool).amount < due {\n', '            if due == 0 {\n')], 'stage2_due_lender_leaves'),
 ('DU7', "rule 24: a position row that holds nothing but a due figure is removed (the figure is lost and `DUE` keeps it; the model's DueRowRemoved)", [(D, '        if p == Position::default() {\n', '        if (Position { due: [0, 0], ..p }) == Position::default() {\n')], 'stage2_due_cover_excess'),
 ('DU8', "K4: a cover's excess is sent without asking the POOL row: THE STOP RETURNS, every action whose K1 covers that account is refused in the token service's words (the model's ExcessUntested)", [(D, '        let owed = excess > 0 && {\n', '        let owed = excess > 0 && false && {\n')], 'an_emptied_pool_row'),
 ('DU8v', "K4: the same fault under the model's vector", [(D, '        let owed = excess > 0 && {\n', '        let owed = excess > 0 && false && {\n')], 'stage2_due_cover_excess'),
 ('DU9', "K4: an excess the row does not hold is dropped: neither figure rises (the model's ExcessDropped)", [(D, '                    p.due[t] = mine;\n                    self.debt[t].due = all;\n', '                    let _ = (mine, all);\n')], 'stage2_due_cover_excess'),
 ('DU9b', "I19: the covered account's figure rises by the excess and `DUE` does not", [(D, '                    p.due[t] = mine;\n                    self.debt[t].due = all;\n', '                    p.due[t] = mine;\n                    let _ = all;\n')], 'stage2_due_cover_excess'),
 ('DU10', "K4: an excess that is owed is counted as collateral too (`held[t]`: it could be borrowed against and withdrawn; the model's ExcessOwedHeld)", [(D, '                    p.due[t] = mine;\n                    self.debt[t].due = all;\n', '                    p.due[t] = mine;\n                    p.held[t] = add(p.held[t], excess)?;\n                    self.debt[t].due = all;\n')], 'stage2_due_cover_excess'),
 ('DU11', "9m step 3: a margin `take` borrows without asking the POOL row (`pool is lent out` lost: the borrow's transfer is the token service's to refuse; the model's BorrowRowUnasked)", [(R, '                if self.w.look(token, &at).amount < borrowed {\n', '                if self.w.look(token, &at).amount < borrowed && borrowed == 0 {\n')], 'stage2_due_cover_excess'),
 ('DU12', 'rule 24: `claimDue` asks the POOL row for a token nothing is due of (every answer is the same; a read more)', [(D, '            if due == 0 || self.w.look(token, &pool).amount < due {\n', '            if self.w.look(token, &pool).amount < due || due == 0 {\n')], 'claim_due_asks_for_one_position'),
 ('DU12b', "rule 24: `claimDue` stops at the first token whose figure waits or is nothing (the token after it is not paid; the model's note 3, each token on its own)", [(D, '            if due == 0 || self.w.look(token, &pool).amount < due {\n                continue;\n', '            if due == 0 || self.w.look(token, &pool).amount < due {\n                break;\n')], 'claim_due_pays_the_token'),
 ('DU13', 'rule 24: `claimDue` with nothing due says `pool is lent out`', [(D, '        if p.due == [0, 0] {\n            return Err("nothing to claim");\n        }\n        let pool = self.pool_at();\n', '        let pool = self.pool_at();\n')], 'stage2_due_lender_leaves'),
 ('DU13u', 'upgrade: the same fault under the upgrade test (a market of stage 1 owes nobody: `nothing to claim`)', [(D, '        if p.due == [0, 0] {\n            return Err("nothing to claim");\n        }\n        let pool = self.pool_at();\n', '        let pool = self.pool_at();\n')], 'upgrade::'),
 ('DU14', "rule 24: `claimDue` pays and leaves `DUE[t]` as it was (I19, I1')", [(D, '            d.due = d.due.checked_sub(due).ok_or("fault: pool due")?;\n            p.due[t] = 0;\n', '            d.due = d.due.checked_sub(0).ok_or("fault: pool due")?;\n            p.due[t] = 0;\n')], 'stage2_due_lender_leaves'),
 ('DU14b', "rule 24: `claimDue` pays and leaves the account's figure as it was (it could be claimed again)", [(D, '            d.due = d.due.checked_sub(due).ok_or("fault: pool due")?;\n            p.due[t] = 0;\n', '            d.due = d.due.checked_sub(due).ok_or("fault: pool due")?;\n            p.due[t] = due;\n')], 'stage2_due_lender_leaves'),
 ('DU15', 'event 7 does not say `due`', [(C, '                    due: d.due,\n', '                    due: 0,\n')], 'stage2_due_lender_leaves'),
 ('DU16', "event 10 says the two due figures in each other's place", [(C, '                    dueBase: p.due_base,\n                    dueQuote: p.due_quote,\n', '                    dueBase: p.due_quote,\n                    dueQuote: p.due_base,\n')], 'stage2_due_cover_excess'),
 ('DU18', "upgrade: a market's `DUE` does not start at zero", [(D, '        earn_edge: 0,\n        due: 0,\n', '        earn_edge: 0,\n        due: 1,\n')], 'upgrade::'),
]

# ---- A COVER AND THE BOOK'S LEVELS (the coordinator's rulings A, B and D of 19 Dec; the model's c75c421046, its
# ---- note 25): a cover takes a level only when the pool's leg has reached its price; a level at which it can
# ---- trade nothing is no level; a level whose figures would not take the fill is no level for a cover. The
# ---- model's plants and where each is here: CoverPaysAnyLevel LV1, LevelEndsCover LV2, LevelFigureUnasked LV4.
# ---- NO TWIN: DryCoverUnsaid (the alarm is the model's step check, not a text or an event of the service).
# ---- NO PLAY: ruling A's line with ruling B in force (a level the pool's price HAS reached of which nothing can
# ---- be paid, at a pool that sells nothing): the model has none either, and LV2 takes both out; LV1 shows A
# ---- standing when B is gone. The three other adds ruling D asks (`due`, `unclaimed`, the fee pot) and the
# ---- selling side of B at the quote floor: read beside the model's lines, no state.
FAULTS_FAR = [
 ('LV1', "ruling B out alone: a cover takes a level the pool's price has not reached, at whatever price it names (the model's CoverPaysAnyLevel: eleven atoms of the ask at 600,000 are paid 6,600,704; a level of which nothing can be paid is still no level)", [(D, '                if !reached {\n                    break;\n                }\n', '                if !reached && false {\n                    break;\n                }\n')], 'far::an_order_worse'),
 ('LV2', "rulings A and B out, THE WHOLE READING BEFORE 19 DEC (the model's LevelEndsCover): a far ask of which the cover can pay nothing ends the trial's sale as out of collateral: `nothing to cover` and A FALSE EVENT 19 with the position's whole debt", [(D, '                if !reached {\n                    break;\n                }\n', '                if !reached && false {\n                    break;\n                }\n'), (D, '                if o.cover {\n                    no_levels = true;\n                    continue;\n                }\n', '                if o.cover && unfit {\n                    no_levels = true;\n                    continue;\n                }\n')], 'far::an_order_worse'),
 ('LV2e', "the same reading before 19 Dec, asked for THE EVENT: a spot sale's K1 beside a far ask says event 19 with the position's whole debt (the false shortfall itself)", [(D, '                if !reached {\n                    break;\n                }\n', '                if !reached && false {\n                    break;\n                }\n'), (D, '                if o.cover {\n                    no_levels = true;\n                    continue;\n                }\n', '                if o.cover && unfit {\n                    no_levels = true;\n                    continue;\n                }\n')], 'far::a_far_ask_says'),
 ('LV3', "ruling B's end said as out of collateral: a level the pool's price has not reached ends the sale as if the collateral could pay no more (a false event 19 by the other door)", [(D, '                if !reached {\n                    break;\n                }\n', '                if !reached {\n                    s.out_of_collateral = true;\n                    break;\n                }\n')], 'far::an_order_worse'),
 ('LV4', "ruling D out: a cover's fill is made without asking whether the level's accumulator takes it: the cover is `overflow`, and every action whose K1 comes to that level (the model's LevelFigureUnasked; the state is set by hand)", [(D, '            let unfit = o.cover && !nothing && {\n', '            let unfit = o.cover && !nothing && false && {\n')], 'far::a_level_whose_figures'),
 ('LV5', "ruling B too far, a cover that BUYS: no ask is ever reached (a level at the pool's own price is not taken)", [(D, '                    !math::buy_fits(x, y, 1, Bound::Grid(p))\n', '                    !math::buy_fits(x, y, 1, Bound::Grid(p)) && false\n')], 'far::a_level_the_pools_price'),
 ('LV5s', 'ruling B too far, a cover that SELLS: no bid is ever reached', [(D, '                    math::sell_proceeds(x, y, by_price) == 0\n', '                    math::sell_proceeds(x, y, by_price) == 0 && false\n')], 'stage2_cover_step_levels'),
 ('LV6', "ruling D's other half lost: a fill at a level whose accumulator would pass its type is made anyway (a taker's own take there is no longer `overflow`; the state is set by hand)", [(R, '        g.acc = g\n            .acc\n            .checked_add(math::acc_step(paid, g.s))\n            .ok_or(OVERFLOW)?;\n', '        g.acc = g.acc.saturating_add(math::acc_step(paid, g.s));\n')], 'far::a_takers_own_take'),
]

# ---- SHAPE (a) AND RULING C (the coordinator's rulings of 19 Dec; the model's 6a8cdcacec, its note 27): a pool leg
# ---- that pays out token t ends where `R[t] - floor[t] = SD[t]`; the exit slice's cut keeps the floors, the debt
# ---- limit of `R - floor` and I16 for the weakest of each token (at the average and at the pool as it stands); K1
# ---- follows a clock step whose slice paid; ONE reading of the debt limit, `R - floor` (the borrow, the slice, C3);
# ---- C4b also asks the tokens at the pool as it stands. The model's plants and where each is here:
# ---- LegReadsWholeReserve RC1, SliceUnaskedI16 RC2, DebtLimitOfReserve RC5 + RC7 + RC8 (its three places, one
# ---- each), ClockK1ChargedOnly RC6, InterestPastSellable RC9, SliceIgnoresDebtLimit Q14b (restated).
# ---- NO PLANT, ON THE COORDINATOR'S WORD: the floor in the line read AT THE AVERAGE (the model's LineFloorUnread,
# ---- reading (alpha): `z >= floor` in M3, the least cover, C4b's `can`, I16). It leaves the average's reading with
# ---- the model's next tip; one play follows it meanwhile (`leaving::a_trade_leaves`, its last step).
FAULTS_C = [
 ('RC1', "shape (a) out: a take's pool leg ends where `R = SD`, not where `R - floor = SD` (the model's LegReadsWholeReserve)", [(R, '                lent.saturating_add(crate::debt::floor_of(self.m.bp, t))\n', '                lent\n')], 'leaving::a_trade_leaves'),
 ('RC1v', "shape (a) out, under the model's vectors of a state made by hand (`payBack`'s sale and a take beside a pool at its floor)", [(R, '                lent.saturating_add(crate::debt::floor_of(self.m.bp, t))\n', '                lent\n')], 'stage2_hold_cannot_cover'),
 ('RC2', "C5: the slice's cut does not ask I16 of the weakest (the model's SliceUnaskedI16)", [(D, '        if self.weak.is_empty() {\n            return true;\n        }\n        let average = if self.band {\n', '        if self.weak.len() < 3 {\n            return true;\n        }\n        let average = if self.band {\n')], 'leaving::an_exit_slice'),
 ('RC3', "C5: the cut asks I16 with the reserves at the average only, not with the pool as the slice would leave it", [(D, '            [average, r].iter().all(|rr| {\n', '            [average].iter().all(|rr| {\n')], 'leaving::'),
 ('RC4', "C5: the cut asks I16 with the pool as the slice would leave it only, not with its reserves at the average", [(D, '            [average, r].iter().all(|rr| {\n', '            [r].iter().all(|rr| {\n')], 'leaving::'),
 ('RC5', "C5: the cut's debt limit reads the whole reserve, not what the pool can sell (the model's DebtLimitOfReserve, at the slice)", [(D, '            let can = fig::sellable(r[t], self.floors[t]);\n', '            let can = r[t];\n')], 'leaving::a_whole_exit'),
 ('RC6', "K1c (b): K1 follows only a clock step whose interest was due, not one whose slice paid (the model's ClockK1ChargedOnly)", [(R, '        if due || paid > 0 {\n', '        if due || paid > u64::MAX {\n')], 'leaving::an_exit_slice'),
 ('RC7', "C3: `at its limit` reads the debt limit of the whole reserve (the model's DebtLimitOfReserve, at the rate)", [(D, '                    can_sell[t],\n', '                    reserves[t],\n')], 'leaving::a_whole_exit'),
 ('RC7u', "C3's figure: `at its limit` of the whole reserve (the figures' own test)", [(FG, '    let at_limit = sd > 0 && sd as u128 * PPM as u128 >= p.debtLimitPpm as u128 * can_sell as u128;\n', '    let at_limit = sd > 0 && sd as u128 * PPM as u128 >= p.debtLimitPpm as u128 * r as u128;\n')], 'the_rate_steps_as_the_models_does'),
 ('RC7w', "C3's figure: the utilisation reads what the pool can sell (it reads the whole reserve)", [(FG, '        let u = (sd as u128 * PPM as u128 / r.max(1) as u128) as i128;\n', '        let u = (sd as u128 * PPM as u128 / can_sell.max(1) as u128) as i128;\n')], 'the_rate_steps_as_the_models_does'),
 ('RC8', "9m (d): the borrow's debt limit reads the whole reserve (the model's DebtLimitOfReserve, at the borrow)", [(D, '        let can = fig::sellable(r[t], fig::floor_of(self.m.bp, t));\n        if sd as u128 * PPM as u128 > par.debtLimitPpm as u128 * can as u128 {\n', '        let can = r[t];\n        if sd as u128 * PPM as u128 > par.debtLimitPpm as u128 * can as u128 {\n')], 'stage2_creation_debt_limit_floor'),
 ('RC9', "C4b: the tokens at the pool as it stands are not asked: interest is charged past what the pool can sell (the model's InterestPastSellable)", [(D, '                    line.inside(c, owed, b) && stands + b >= line.sd as u128 + line.floor as u128\n', '                    line.inside(c, owed, b) && stands + b >= 0 * (line.sd as u128 + line.floor as u128)\n')], 'leaving::a_trade_leaves'),
 ('RC9f', "C4b: the tokens test without the floor (`R + B >= SD + j`)", [(D, '                    line.inside(c, owed, b) && stands + b >= line.sd as u128 + line.floor as u128\n', '                    line.inside(c, owed, b) && stands + b >= line.sd as u128\n')], 'leaving::a_trade_leaves'),
 ('RC10', "the quote's floor read as the base's (the figures' own test)", [(FG, '    if t == 0 {\n        crate::math::minx(bp)\n    } else {\n        crate::math::MINY\n    }\n', '    let _ = t;\n    crate::math::minx(bp)\n')], 'the_rate_steps_as_the_models_does'),
]

FAULTS = (FAULTS_2F + FAULTS_2AB + FAULTS_2CD + FAULTS_2E + FAULTS_4C + FAULTS_4 + FAULTS_7B + FAULTS_DUE + FAULTS_FAR
          + FAULTS_C)

# NOT FAULTS: changes of the code that no input can tell from the code as it is. They are kept with the reason,
# so that nobody plants them again and reads a green run as a missing test. faults.py does not run them.
EQUIVALENT = [
 ('Q21', '4n: the entry\'s slice moves paid_at', [(QU, '            Some(shares) => (shares as u128).min(waiting) as u64,\n', '            Some(shares) => {\n                q.paid_at = self.now;\n                (shares as u128).min(waiting) as u64\n            }\n')], 'WHY NOTHING CAN SHOW IT. The planted line sets `paid_at = now` in the entry\'s slice, after `slice` has '
  'returned for a market with no live generation. Wherever it runs, `paid_at` is `now` already: '
  '(1) every `enterPool` does C1 first (`Act::new`), and a clock step that runs ends in `slice(None)`, which '
  'writes `paid_at = now` whenever a generation is live, paid or not; (2) when C1 does not step (an earlier '
  'action of the same block stepped the market\'s clock: `now <= clock.time`), that earlier action left '
  '`paid_at = now` if a generation was live, and a request made since then in the block either joined a live '
  'generation or opened one while none was live, which sets `paid_at = now` (18 (d)); (3) nothing between the '
  'C1 of an entry and its 4n slice can make a generation live (only `exitPool` does). So after any action of a '
  'block on a market: no generation is live, or `paid_at` is the block\'s time. The half of the rule that CAN '
  'be seen is `qcarry`: fault Q21b.'),
 ('LE9a', 'W is not read again after a LEND ROW changed (a level\'s change still makes it stale)', [(LN, '        self.w.put_lend_gen(l);\n        self.lend.any = true;\n        self.lend.stale();\n', '        self.w.put_lend_gen(l);\n        self.lend.any = true;\n')], 'WHY NOTHING CAN SHOW IT. The planted line leaves out `stale()` where a lend row is written (`put_lg`), and '
  'keeps it where a level\'s generation is noted (`note`) and at the action\'s end (`lend_done`). W reads of '
  'a lend row its `SL` and nothing else. `put_lg` is called in four places: (1) `lent` (6L), after `rest`, '
  'whose `note` of the same generation made W stale, with no read of W between them; (2) `lend_gone`, after '
  '`remove` or `claim`, whose `settle` ends in a `note` on each of its paths (written, closed, swept), again '
  'with no read of W between (the interest is paid between them, and reads none); (3) `give_notice`, which '
  'changes `SN` and `gacc`, neither of which W reads; (4) `end_notice`, after whose write the action reads W '
  'no more: its checks (`held`, the covers its leaving causes) come before, and the action\'s end makes W '
  'stale itself before the debt rows are written. So where the planted line is reached, W is stale already, '
  'or is as it would be read again, or is not asked again. Planted over the whole stage 2 set at 05b1a3526c: '
  'green, 139 tests. The half that CAN be seen is `note`\'s: fault LE9n; and both together: LE9. Whoever '
  'adds a fifth place that writes a lend row\'s `SL`, or a read of W after `end_notice`\'s, reads this again.'),
 ('EP7a', "rule 4c's entry makes a conversion's K1b, K2's reading and K1a's test (`Act::alone` is not asked; no second K1)", [(R, '        if let Some(sells) = selling.filter(|_| !self.alone) {\n            if self.ahead_of_legs()? > 0 {\n', '        if let Some(sells) = selling {\n            if self.ahead_of_legs()? > 0 {\n')], 'WHY NOTHING CAN SHOW IT. Since `enterPool` makes its K1 first, what a conversion makes before its '
  'legs is `ahead_of_legs` (K1b, then K1a\'s test) and K2\'s reading; the flag keeps the three from rule 4c\'s '
  'entry. Without it: (1) K1b tries the action\'s own legs, and `enterInProportion` gives it none to try '
  '(`tried` is not set): it makes no step; (2) K2 reads the weakest for legs that take from lend levels, and '
  'no leg follows; (3) K1a\'s test may set `hold`, which only passes over the conversion\'s loop, and that '
  'loop makes no leg for two amounts within an atom of the proportion (rule 4b\'s promise; the guard '
  '`fault: leg` holds it). The entry mints the same shares for the same amounts either way. What differs is '
  'what is READ (the weakest of each token, W), which no test here counts. Planted over the proportion set '
  'at a72374ca49: green, 29 tests. The fault that CAN be seen is EP7 (the covers of rule 9\'s legs, with '
  'their K1). Whoever gives rule 4c\'s action a trial of its own (`tried`), or a leg, reads this again.'),
]

# WHAT HAS RUN, AND WHERE.
# 2026-12-18, the first machine: Q1 to Q16 red with the tree at ce4f2027b2 (2f built); the 14 of
# RED_BEFORE_2F red with the tree at 447a6dc661 (before 2f).
# 2026-12-19, a second machine, the tree at 7be8bbc4bb, the 98 of `--todo` as it was then: 86 red, the 14
# among them. Not caught there, and what became of each: Q21 is no fault (EQUIVALENT above; Q21b took its
# place); Q27, Q32, Q33 and Q46 each have a test of their own since (tests/src/direct2f.rs, named as their
# filter); PA5's filter named a vector that never sets the service's defaults (it is red under
# stage2_params_set). UP1 as it was then did not build. Q48 and UP2 to UP5 did not run there for want of stage
# 1's package; they are red on the first machine.
# 2026-12-19, THE TEXTS MOVED TO THE FORMATTED SOURCES (the tree at de609d392e: the merge of the model at
# 6b68675be9, then rustfmt). No plant was written again by hand but PG1's, whose file the merge had
# formatted: each fault was planted on the sources as they were before the format, the planted file was
# formatted as the tree is, and what differs from the formatted file is the plant here; applied to the
# formatted file it gives the formatted planted file byte for byte, for all 114 and for Q21. The texts
# several faults shared went with it (a text is whole lines now). New with the merge: PA6 to PA10 (rule 21's
# tie and the least position), PR1 to PR2u (rule 4b's read under stage 2), RG1 to RG3 (the rig's people). What ran red on the formatted sources is in the report of that day; the whole
# list is to run again on the second machine.
# 2026-12-19, THE FAULTS OF 2c AND 2d (FAULTS_2CD, 68) and the eleven whose text or meaning moved with them
# (Q14 W3 W4 CR1 T1 T2 MV9 EV2 B6 MV7 CK1). On the first machine, the tree at e24ba381e3, 53 were planted,
# one build and one filtered test each: 50 red (the eleven; BW1 to BW4, BW6 to BW9, BW11 to BW15, MV11, MV13,
# MV14, W3b, IN1, IN2, IN4 to IN7, PB1 to PB5, PB7, CV2 to CV11). IN8, IN9 and CV1 were NOT CAUGHT, each by
# a weak test and none by a fault of the service (their lines say what was weak); with the tests mended
# (c6024b30c9, on the merge of the model at 4fc45d2d87) the three are red there.
# NOT PLANTED ANYWHERE YET, 26: K1 K2 K3 K4 K6 K6b K6c K6e K7 K9 K10 E7a E18 Q14b, and the twelve whose
# filter is the whole stage 2 set (BW5 BW10 MV12 MV15 IN3 PB6 K5 K6d K8 K11 B11 E7b; B11 was listed as a
# second B7 until 2e, and a run that named B7 before then planted this one). The whole list is to run
# on the second machine at the tip.
# 2026-12-19, THE FAULTS OF 2e (FAULTS_2E). On the first machine, the tree at 84436ccb71 (2e), a SAMPLE of
# 16, one build and one filtered test each: 14 red (LE54 LE80 LE83 LE22 LE22c LE21e LE45b LE45c LE45e LE30
# LE21 LE55 LE53 LF1). LE9 and LW3 were NOT CAUGHT, each by a hole in what is played and neither by a fault
# of the service. LW3: no vector had a trial that wrote a lend row and then asked W; planted over the whole
# stage 2 set at 05b1a3526c it stayed green (139 tests); it is red under this package's own vector
# `trial-lend-level-settled` (`covers` 1 where the model says 0). LE9 took out ONE of the two places W is made
# stale, and that one cannot be seen (EQUIVALENT above, LE9a: green over the whole stage 2 set). LE9 is now
# both places together (red at 05b1a3526c under `cancel-all-lend-one-by-one`, the audit's I16 and I18), and
# LE9n the level's alone: green over the whole stage 2 set, red under the own vector
# `cover-twice-into-lend-level` (`cover(market, 2)` answers 1 where the model says 2). The rest of the list
# runs on the second machine (one job at 05b1a3526c, which has LE9 and LW3 as they were before this).
# 2026-12-19, `built` AS THE VECTOR WRITES IT (the driver at 01048fe793): SO5b red under `band-speed-zero` (the
# final query answers 47), SO5v red under `m-credit-deposits` by the vector's own event 17.
# 2026-12-19, RULE 4c UNDER STAGE 2 (FAULTS_4C, 11), on the first machine, the tree at f29e872555, one build and
# one filtered test each: ALL 11 RED. EP1 and EP8: `proportion-enter-clock-long` step 7 is `fault: leg` where
# the vector says `too much` (the figure is not that of the rows the entry is made on, so the two amounts
# convert and the guard refuses). EP2: `proportion-enter-crowd` step 22 succeeds where the vector says `too
# much`. EP3: its step 23 is `fault: leg`. EP4: its step 23 says `levels` 1. EP5: `proportion-enter-netted`,
# the leaver's claim is `nothing to claim`. EP7: `proportion-enter-outside-left` step 22 is `fault: leg` (the
# second K1 covered the one still outside and moved the rows). EP9: `proportion-enter-band-edge` step 5
# succeeds. EP1u, EP2u, EP6: the unit test of what the entry asks its world for.
# 2026-12-19, RULE 4 UNDER STAGE 2 (FAULTS_4, 5) and the four whose text or meaning moved with it (EP7, EP7a,
# K1, K2), on the first machine, the tree at a72374ca49, one build and one filtered test each: 8 RED, and EP7a
# green as its reason says (EQUIVALENT above). EN1 and EN2: `cover-before-enter-exact` step 19, 1,000,000,000
# shares and no cover (under EN2 the older `cover-before-enter` stays green: its cover is the clock step's,
# K1c). EN3: `enter-pool-outside-left` step 21 converts (the second K1 covered the one outside). EN4:
# `cover-before-enter-exact-crowd` step 29 converts where the legs are to end. EN5: `enter-pool-outside-left`
# step 21, 995,082 shares for 994,640 (the trial covered in its copy, so K1b made no step). EP7:
# `proportion-enter-outside-left` step 22 `fault: leg`. K1: `cover-before-own-margin` step 8. K2:
# `ahead-borrow` step 16, the audit's I16. BEFORE THE RULE WAS BUILT (the merge of c1e73b6d7c made, the
# service as it was) the two new vectors were red at steps 19 and 29, each run alone.
# 2026-12-19, RULE 7b's BOUND AND ANSWER, K2a, `pool is lent out` (FAULTS_7B, 13) and the three whose text
# moved with them (CK6, LE45c, LE40), on the first machine, the tree at 5e91b49f0d, one build and one filtered
# test each: ALL 16 RED. `lend-leave-bound`: step 141 answers 1, false where the vector says 0, true (CB1, the
# order beyond the 64 goes; CB3, 65 examined) or is `nothing done` (CB4, CB6); step 143 succeeds where the
# vector says `nothing done` (CB3b, 63 examined); step 145 moves the clock, the audit's C1 by the first 64
# (CB7). `cancel-all` of stage 1, step 38: 32, false (CB5) and 33, true (CB9). `lend-leave-free` step 14: 1,
# true (CB8). CB2: the unit test of what the action asks its world for, and nothing else of the suite can see
# it. KA1: `payback-lend-level-ended` step 26, `stopped` 2 and 408,077,866 repaid. PO1 and PO2:
# `lend-earn-pool-lent-out` and `exit-claim-pool-lent-out`, step 15 of each, refused `insufficient balance`
# (Tokens' own refusal of the transfer) where the vector says `pool is lent out`: with the test gone the
# action is still refused whole, and what the vectors hold is the TEXT. CK6: the direct test of the actions C1
# leaves out. LE45c: `cancel-all-lend-stays` step 25. LE40: `payback-lend-level-held` step 44. BEFORE THE
# BUILD (the merge a93b897b5a made, the service as it was) `payback-lend-level-ended` was red at step 26 and
# the two `pool is lent out` vectors were green.
# 2026-12-19, AFTER THE MERGE OF STAGE 1's ae4dfb06ca (head's long account names, the psio pin 5961571cc5; the
# tools are this tree's copy of tools-h5, and the upgrade test's package is stage 1's ae4dfb06ca built at that
# pin: `EX_STAGE1_PACKAGES=.../build/stage1-handoff/ae4dfb06ca-psio-5961571c`, which every run names from now
# on), on the first machine, the tree at cf94b0dc76, one build and one filtered test each: 4 of 4 RED. RG4
# (new): stage 1's test of a hashed person is refused by the rig (`tkbznonku` beside `karol3`, judged by the
# number's text). RG3: the rig takes a second person out of the order of the numbers. CK6 (its text follows
# `cancel_all`'s answer, now `CancelAllOut`): the direct test of the actions C1 leaves out. CB1, again after
# the record moved: `lend-leave-bound` step 141. NOT PLANTED: the rig's own three names. With `carol3` for
# `karol3` every join test stops at the rig's people (seen at the merge itself, cf221a4562, before the mend).
# THE TREE's NUMBERS NO LONGER FOLLOW THE TEXT, so RG2 (the pool sorted by name) can now be red under a
# vector too, not only under the unit test's numbering; not run.
# 2026-12-19, THE DUE FIGURE (FAULTS_DUE, 24) and the thirteen whose text moved with it (IN2 CV2 CV3 CV8 K9 LE1
# LE2 LE2b LE27 LE28 LE29 LE47 PO1), on the first machine, the tree at a0b18e4144, one build and one filtered
# test each: ALL 37 RED. `due-lender-leaves`: step 15, the cancel refused `pool is lent out` (DU1); the audit's
# I1' there (DU3, DU4: the interest dropped, or counted twice) and I19 (DU3b); step 16, `claimDue` succeeds where
# the vector says `pool is lent out` (DU5: the row holds a part) or is refused `insufficient balance`, the token
# service's own words (DU6); step 20, I19 and I1' (DU14, DU14b); step 21, `pool is lent out` for `nothing to
# claim` (DU13); event 7 at step 15 (DU15). `due-claim-filled` step 15: the claim refused whole (DU2); I19's step
# for an order that stays (DU2b). `due-cover-excess`: step 23, the poke refused `insufficient balance` (DU8v);
# the audit's I1' and I19 (DU9, DU9b), I9 (DU10: 99 counted and not in the row), event 10 (DU16); step 24, the
# margin take refused `insufficient balance` for `pool is lent out` (DU11); step 25, I19 (DU7: carol's row went
# with her last collateral, `DUE` 99 and no position). DU7 WAS GREEN under `due-lender-leaves` (its first
# filter): the lender of both those vectors keeps a lend order, so his row stays whatever the plant does.
# `an_emptied_pool_row_does_not_stop_the_market`: THE STOP RETURNS, alice's poke is refused `insufficient
# balance` (DU8). The two unit tests: a second `look` (DU12), `pool is lent out` where the quote is to be paid
# (DU12b). The upgrade test: `pool is lent out` for `nothing to claim` (DU13u), the audit's I1' (DU18). The
# thirteen: PO1 `lend-earn-pool-lent-out` step 15, `insufficient balance`; IN2 `interest-pin` step 6 and LE1,
# LE2, LE28 `lend-earn-settle` steps 7 and 10, I1'; LE2b its events; LE27 I11; CV2 `least-cover-partial` and CV3
# `least-cover-whole` step 9; CV8 `cover-step-whole` step 8, I9 and I10; K9 `hold-cannot-cover` step 7, `fault:
# cover`; LE47 the own vector `notice-earns-nothing-beside-earning` step 16; LE29 `lend-leave-free` step 17.
# 2026-12-19, A COVER AND THE BOOK'S LEVELS (FAULTS_FAR, 7), on the first machine, the tree at debdba3dd8, one
# build and one filtered test each: ALL 7 RED. The far-ask plays (`tests/src/far.rs`, the model's answers written
# when the test runs): LV2, the reading before 19 Dec: with the ask at the grid's top, step 12, `cover` is refused
# `nothing to cover` where the model makes two steps that sell nothing (the play with no ask passes before it);
# LV3 the same by the other door; LV1: the plays with the ask at the top and at 10,000,000 pass (ruling A stands
# alone) and with the ask at 600,000 the cover sends 4 transfers where the model sends none: 11 atoms for
# 6,600,704. LV5: `cover` answers 2 where the model buys 24,919 atoms of the ask at the pool's price and answers 1.
# LV4 (the accumulator set by hand): `cover` is `overflow`. LV6 (by hand): the taker's take is accepted. LV5s:
# `cover-step-levels` step 11, 2 transfers for 8 (no bid taken).
# LV2e, the tree at 1aba86b1ec: RED. `a_far_ask_says_no_shortfall`, the ask at the grid's top: the spot sale's
# K1 says `coverShort` (1, 1, 63760): THE FALSE EVENT 19, her whole debt as the shortfall (the play with no ask
# passes before it).
RED_WITH_2F = ['Q%d' % i for i in range(1, 17)]
RED_BEFORE_2F = ['W1', 'W2', 'W3', 'W4', 'O1', 'O2', 'O3', 'CR1', 'CR2', 'CR3', 'T1', 'T2', 'T4', 'T5']
# `--todo`: the rest of 2f, then what of 2a and 2b never ran, then the 14 to run again.
TODO = ([f[0] for f in FAULTS_2F if f[0] not in RED_WITH_2F]
        + [f[0] for f in FAULTS_2AB if f[0] not in RED_BEFORE_2F]
        + RED_BEFORE_2F)
