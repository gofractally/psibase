"""THE PLANTED FAULTS of the Ex service, stage 2 (sub-stages 2a to 2d and 2f): the data of faults.py.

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
     (R, '    // lendable order is 2e.)\n    let mut act = Act::quiet(w, market)?;\n', '    // lendable order is 2e.)\n    let mut act = Act::new(w, market)?;\n'),
     (R, 'pub fn cancel_all<W: World>(w: &mut W, market: u32) -> R<u32> {\n    let mut act = Act::quiet(w, market)?;\n', 'pub fn cancel_all<W: World>(w: &mut W, market: u32) -> R<u32> {\n    let mut act = Act::new(w, market)?;\n')], 'the_actions_c1_leaves_out'),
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
 ('Q14', "18s: the slice is not cut to the pool's floors", [(QU, '            xr >= minx\n                && yr >= math::MINY\n                && sd[0] * 1_000_000 <= limit * xr as u128\n', '            let _ = minx;\n            sd[0] * 1_000_000 <= limit * xr as u128\n')], 'stage2_exit_queue_floors'),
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
 ('BW6', 'M4 (d): the debt limit is not asked', [(D, '        if sd as u128 * PPM as u128 > par.debtLimitPpm as u128 * r[t] as u128 {\n            return Err("over the debt limit");\n        }\n', '')], 'stage2_creation_limits'),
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
 ('IN2', "C4: the interest is not counted into the fee pot (the audit: I1')", [(D, '                    *pot = add(*pot, i)?;\n                }\n            }\n            if borrow {\n', '                    let _ = pot;\n                }\n            }\n            if borrow {\n')], 'stage2_interest_pin'),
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
 ('CV2', 'K3: a cover step always covers the whole debt', [(D, '        let target = self.least_cover(who, t, d, least, ahead, action.as_ref());\n', '        let target = d.max(least.min(0)).max(action.map_or(0, |_| 0));\n')], 'stage2_least_cover_partial'),
 ('CV3', 'K3: a remainder that is not of size is left', [(D, '        if target < d && !sized {\n            d\n        } else {\n            target\n        }\n', '        let _ = sized;\n        target\n')], 'stage2_least_cover'),
 ('CV4', "K4: a cover's sale passes cover_levels_max (the audit: I13)", [(D, '                levels: par.coverLevelsMax,\n', '                levels: u32::MAX,\n')], 'stage2_cover_step_levels'),
 ('CV5', 'K5: no penalty', [(D, '        let due = math::mul_div_floor64(s.sold, par.penaltyPpm as u64, PPM) as u64;\n', '        let due = 0 * math::mul_div_floor64(s.sold, par.penaltyPpm as u64, PPM) as u64;\n')], 'stage2_cover_step_tenth'),
 ('CV6', 'K5: a step made ahead of an action pays its sender the reward', [(D, '        let reward = if to_pot {\n', '        let reward = if to_pot && false {\n')], 'stage2_ahead_borrow'),
 ('CV7', 'K4: a cover does not carry the average', [(D, '            self.clock.slow += moved;\n', '')], 'stage2_cover_step_whole'),
 ('CV8', "K4: what a cover raised over the debt is paid into the SENDER's margin row", [(D, '        let me = margin_row(self.ex, who, id);\n        send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &cover);\n', '        let me = margin_row(self.ex, self.sender, id);\n        send(self.w, tokens[t], &pool, &me, excess, TERMS_MARGIN, &cover);\n')], 'stage2_cover_step_whole'),
 ('CV9', "K5: the reward is paid to the covered account's own spot row (the audit: I10)", [(D, '        let to = spot(self.ex, self.sender);\n        let leg = Leg {\n            w: "reward",\n', '        let to = spot(self.ex, who);\n        let leg = Leg {\n            w: "reward",\n')], 'stage2_cover_step_whole'),
 ('CV10', "a cover's trade is not handed to the index service", [(D, '            self.w.index(r);\n        }\n        Ok(Step {\n', '            let _ = r;\n        }\n        Ok(Step {\n')], 'stage2_cover_step_whole'),
 ('CV11', 'event 13 is not said', [(D, '        self.cover_events.push(Event::Covered {\n            market: id,\n            token: tokens[t],\n            sold: s.sold,\n            raised: s.raised,\n            penalty,\n            time: self.now,\n        });\n', '')], 'stage2_cover_step_whole'),
 # ---- K1 with K1a, K1b, K1c; rule 14; the service's rule at K5 and K6
 ('K1', "K1 passes over the sender's own position before its take", [(D, '        let mut n = self.k1_steps(false)?;\n        let (more, ends) = self.k1b()?;\n', '        let mut n = self.k1_steps(true)?;\n        let (more, ends) = self.k1b()?;\n')], 'stage2_cover_before_own_margin'),
 ('K2', 'K1b: no cover step ahead of the action that causes it', [(D, '        let (more, ends) = self.k1b()?;\n', '        let (more, ends) = (0, false);\n')], 'stage2_ahead_borrow'),
 ('K3', 'K1a: the legs do not end while somebody is outside', [(D, '        self.hold = self.somebody_outside() || ends;\n', '        self.hold = ends && false;\n')], 'stage2_hold_take_ends'),
 ('K4', 'K1c: the clock step makes no cover step', [(R, '        if due {\n            self.k1_steps(false)?;\n        }\n', '')], 'stage2_clock_covers'),
 ('K5', 'K1: more cover steps than covers_per_action', [(D, '        while n.saturating_add(done) < most && self.cover_one(pass_own)? {\n', '        while n.saturating_add(done) < most.max(u32::MAX) && self.cover_one(pass_own)? {\n')], 'stage2_'),
 ('K6', 'K1 does not take turns: quote before base, always (the rule before)', [(D, '        if self.clock.cover_turn == 0 {\n', '        if self.clock.cover_turn == 0 && false {\n')], 'stage2_turn_long_short'),
 ('K6b', "K1's turn is not kept: a step leaves it where it was (the audit: K1's turn)", [(D, '            self.clock.cover_turn = next;\n', '')], 'stage2_turn_long_short'),
 ('K6c', "K1's turn is not said: event 8 says quote, always", [(C, '                    coverTurn: c.cover_turn,\n', '                    coverTurn: 1 | (c.cover_turn & 0),\n')], 'stage2_turn_long_short'),
 ('K6d', 'event 8 is not said by a cover step that only moved the turn', [(D, '        if moved != 0 || self.clock.cover_turn != next {\n            self.clock.slow += moved;\n            self.clock.cover_turn = next;\n            self.w.put_clock(&self.clock);\n            self.stepped = true;\n', '        if moved != 0 || self.clock.cover_turn != next {\n            self.clock.slow += moved;\n            self.clock.cover_turn = next;\n            self.w.put_clock(&self.clock);\n            self.stepped = self.stepped || moved != 0;\n')], 'stage2_'),
 ('K6e', "K1's turn at createMarket is base", [(D, 'pub const FIRST_TURN: u8 = 1;\n', 'pub const FIRST_TURN: u8 = 0;\n')], 'stage2_clock_average'),
 ('K7', 'rule 14: `cover` with nobody to cover is accepted', [(D, '        if n == 0 {\n            return Err("nothing to cover");\n        }\n', '')], 'stage2_cover_step_whole'),
 ('K8', 'rule 14: the steps of the clock step are not counted toward max', [(D, '        let mut n = self.k1_covers;\n        while n < max && self.cover_one(false)? {\n', '        let mut n = 0;\n        while n < max && self.cover_one(false)? {\n')], 'stage2_'),
 ('K9', "the service's rule at K5 and K6: the step is made untried", [(D, '            if step.cannot {\n', '            if step.cannot && false {\n')], 'stage2_hold_cannot_cover'),
 ('K10', 'event 19 is not said', [(R, '            self.w.emit(Event::CoverShort {\n                market: self.m.id,\n                token,\n                short,\n                time: self.now,\n            });\n', '            let _ = (token, short);\n')], 'stage2_hold_cannot_cover'),
 ('K11', "a spot take says only the covers made before its legs, not the clock step's", [(R, '        } else {\n            self.k1_covers\n        };\n', '        } else {\n            l.covers\n        };\n')], 'stage2_'),
 # ---- 9b's second bound; events 7 and 18; S2 with a cover
 ('B7', '9b: a pool leg may pay out what is lent (the audit: I8)', [(R, '        let lent = (self.debt[0].sd, self.debt[1].sd);\n', '        let lent = (0 * self.debt[0].sd, 0 * self.debt[1].sd);\n')], 'stage2_'),
 ('E7a', 'event 7 is not said where only the weakest position changed', [(D, '            if said(&self.debt[t]) != said(&self.debt0[t]) || weak != self.weak0[t] {\n', '            if said(&self.debt[t]) != said(&self.debt0[t]) || (weak != self.weak0[t] && false) {\n')], 'stage2_cover_step_whole'),
 ('E7b', 'event 7 is said for what the division left alone', [(D, '            if said(&self.debt[t]) != said(&self.debt0[t]) || weak != self.weak0[t] {\n', '            if self.debt[t] != self.debt0[t] || weak != self.weak0[t] {\n')], 'stage2_'),
 ('E18', 'event 18 is sent to everybody', [(C, '                stream(\n                    &Audience::of(&[account.value]),\n                    ui::COVERS_FIRST,\n', '                stream(\n                    &Audience::Public,\n                    ui::COVERS_FIRST,\n')], 'stage2_hold_read_answers'),
 ('W3b', "S2: while a cover is being made, ANY account's margin row may be debited", [(R, '    if w.sender() != owner && covered != Some(owner) {\n', '    if w.sender() != owner && covered.is_none() {\n')], 'a_margin_row_is_debited'),
 ('Q14b', '18s: the slice is not cut to the debt limit', [(QU, '                && sd[0] * 1_000_000 <= limit * xr as u128\n                && sd[1] * 1_000_000 <= limit * yr as u128\n', '                && (sd[0] + sd[1] + limit) as u128 * 0 == 0\n')], 'stage2_exit_queue_debt_limit'),
]

FAULTS = FAULTS_2F + FAULTS_2AB + FAULTS_2CD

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
# filter is the whole stage 2 set (BW5 BW10 MV12 MV15 IN3 PB6 K5 K6d K8 K11 B7 E7b). The whole list is to run
# on the second machine at the tip.
RED_WITH_2F = ['Q%d' % i for i in range(1, 17)]
RED_BEFORE_2F = ['W1', 'W2', 'W3', 'W4', 'O1', 'O2', 'O3', 'CR1', 'CR2', 'CR3', 'T1', 'T2', 'T4', 'T5']
# `--todo`: the rest of 2f, then what of 2a and 2b never ran, then the 14 to run again.
TODO = ([f[0] for f in FAULTS_2F if f[0] not in RED_WITH_2F]
        + [f[0] for f in FAULTS_2AB if f[0] not in RED_BEFORE_2F]
        + RED_BEFORE_2F)
