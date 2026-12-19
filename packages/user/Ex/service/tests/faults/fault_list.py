"""THE PLANTED FAULTS of the Ex service, stage 2 (sub-stages 2a, 2b and 2f): the data of faults.py.

A fault is (id, what it is, [(file under packages/user/Ex, the text that is there, the text planted, how many
times the text is there: 1 unless given)], the filter of tests/run.sh that must go red).

A fault belongs here when a test must fail from it WITHOUT a change of the interface. When code a fault names
is changed, `faults.py --check` says which texts are no longer there.
"""

# The files.
R, TW, QU = 'service/src/rules.rs', 'service/src/rules/two.rs', 'service/src/rules/queue.rs'
M, P = 'service/src/math.rs', 'service/src/params.rs'
C, L = 'service/src/chain.rs', 'service/src/lib.rs'
Q, PL = 'query-service/src/lib.rs', 'client-plugin/src/wire.rs'

# Texts several faults name: of 2a and 2b.

DEBIT_M = 'debit_margin(self.w, self.sender, self.m.id, token, to, amount, terms, leg)'
TO_MARGIN = '            debit_spot(act.w, sender, token, &to, amount, TERMS_MARGIN, &leg)?;'
HELD_UP = '            p.held[t] = add(p.held[t], amount)?;'
BAND_IF = '        if self.open & part::BAND == 0 || self.params.speedPpm == 0 {'
C2_LINE = '                self.clock = ClockRow { market: id, time: now, slow: math::slow_after(c.slow, x, y, self.params.slowWindow, dt) };'
SAY_8 = '        if self.stepped {\n            self.w.emit(Event::ClockChanged(self.clock.clone()));\n        }'
SAY_16 = '        if self.params_said {\n            self.w.emit(Event::ParamsChanged(self.m.id, self.params));\n        }'


# Of 2f.

SPLIT = '        let mut parts: Vec<u64> = gens.iter().map(|g| (n as u128 * g.qr as u128 / waiting) as u64).collect();'
LEFT = '''        for (i, g) in gens.iter().enumerate() {
            if left > 0 && parts[i] < g.qr {
                parts[i] += 1;
                left -= 1;
            }
        }'''
STEP = '                let (step, rem) = w(pay).shl(QACC_BITS).add(wide(&gen.rem[t])).divrem(w(gen.qs));'
RETIRE = '            q.retired = add(q.retired, retired)?;'
SHARES_IN = '        debit_spot(self.w, sender, self.m.share_token, &queue_row(ex, market), shares, TERMS_QUEUE, &leg)'
BURN = '        send(self.w, self.m.share_token, &queue, &Address::own(ex), burn, TERMS_OWN, &leg);'
BACK = '        pay_person(self.w, self.m.share_token, &queue, sender, returned, &leg);'
SWEEP_POT = '        self.p.fx = add(self.p.fx, gen.due[0])?;\n        self.p.fy = add(self.p.fy, gen.due[1])?;'
NET = '        self.slice(Some(sh))?;'


# ---- SUB-STAGES 2a AND 2b (the margin account, the wall, the clock, the band, rules 20 and 21, the upgrade).
FAULTS_2AB = [
 # ---- the wall (vectors-2.md: "a spot take paid from MARGIN"; the cover step's is 2d)
 ('W1', 'wall: a spot action pays from the margin row', [(R, '        if self.margin {\n            ' + DEBIT_M, '        if true {\n            ' + DEBIT_M)], 'stage2_band_level_beyond'),
 ('W2', 'wall, m-take: a margin take\'s delivery is paid into SPOT', [(R, '        if self.margin {\n            let to = margin_row(self.ex, self.sender, self.m.id);', '        if false {\n            let to = margin_row(self.ex, self.sender, self.m.id);')], 'stage2_m_take_from_margin'),
 ('W3', 'S2: the guard removed', [(R, '    if w.sender() != owner {\n        return Err("fault: margin");', '    if false {\n        return Err("fault: margin");')], 'a_margin_row_is_debited'),
 ('W4', 'S2 on chain: a margin take pays from ANOTHER account\'s margin row (stopped by S2\'s function)', [(R, DEBIT_M, 'debit_margin(self.w, self.ex, self.m.id, token, to, amount, terms, leg)')], 'stage2_m_take_from_margin'),
 # ---- m-open ("opening on 0x21 or 0x23")
 ('O1', 'm-open: the margin row opened on 0x23', [(TW, 'w.open_row(token, &at, TERMS_MARGIN);', 'w.open_row(token, &at, TERMS_SPOT);')], 'stage2_m_open_terms'),
 ('O2', 'm-open: the margin row opened on 0x21', [(TW, 'w.open_row(token, &at, TERMS_MARGIN);', 'w.open_row(token, &at, TERMS_POOL);')], 'stage2_m_open_terms'),
 ('O3', 'openMargin steps the market\'s clock', [(TW, '    margin_token(w.config2().open, &m, token)?;\n    let at = margin_row(w.ex(), w.sender(), market);', '    margin_token(w.config2().open, &m, token)?;\n    Act::new(w, market)?.done()?;\n    let at = margin_row(w.ex(), w.sender(), market);')], 'stage2_m_open_terms'),
 # ---- m-credit ("held raised by the amount named instead of by reading the row")
 ('CR1', 'm-credit: held is never raised by reading the row (only by the amounts actions name)', [(R, '            p.held[t] = p.held[t].max(self.w.look(token, &row).amount);', '            let _ = (token, &row);')], 'stage2_m_credit'),
 ('CR2', 'credit says no positionChanged when nothing changed', [(TW, '    act.said = true;\n', '')], 'stage2_m_credit'),
 ('CR3', 'credit runs no clock step', [(TW, '    let mut act = Act::new(w, market)?;\n    if act.open & part::MARGIN == 0 {', '    let mut act = Act::quiet(w, market)?;\n    act.open = act.w.config2().open;\n    if act.open & part::MARGIN == 0 {')], 'stage2_m_credit'),
 # ---- m-take
 ('T1', '9m: a margin take that needs more than is held is not refused', [(R, '            if pay > p.held[pays] {\n                return Err(BORROWING);\n            }\n', '')], 'stage2_m_take_refusals'),
 ('T2', '9m: held is not changed by the take', [(R, '            self.set_position(p);\n        }\n        if !self.dry {\n            self.settle_legs(buy, &l, 0)?;', '        }\n        if !self.dry {\n            self.settle_legs(buy, &l, 0)?;')], 'stage2_m_take_from_margin'),
 ('T4', '6m: a margin order is not answered `margin cannot rest`', [(R, '    if o.mode != 0 && act.open & part::MARGIN != 0 {\n        // 6m', '    if false {\n        // 6m')], 'stage2_m_take_refusals'),
 ('T5', 'a take in margin mode while MARGIN is closed is made as a spot take', [(R, '    if mode != 0 {\n        return Err(MARGIN);\n    }\n    take_args(side, amount, worst)', '    if false {\n        return Err(MARGIN);\n    }\n    take_args(side, amount, worst)')], 'stage2_open_bits_closed_texts'),
 # ---- the moves (rule 12)
 ('MV1', 'toSpot, withdrawMargin: held not lowered', [(TW, '            p.held[t] -= amount;\n', '')], 'stage2_m_move_free'),
 ('MV2', 'toMargin: the margin row paid on 0x23', [(TW, TO_MARGIN, TO_MARGIN.replace('TERMS_MARGIN', 'TERMS_SPOT'))], 'stage2_m_move_free'),
 ('MV3', 'withdrawMargin pays the spot row, not the own balance', [(TW, 'let (to, terms) = if which == Move::ToSpot {', 'let (to, terms) = if true {')], 'stage2_m_move'),
 ('MV4', 'a move out of more than is counted is not refused', [(TW, '            if p.held[t] < amount {\n                return Err(NO_FUNDS);\n            }\n', '')], 'stage2_m_move_refusals'),
 ('MV5', 'a token that is not the market\'s is taken as its quote', [(TW, '        Err("not this market\'s token")', '        Ok(1)')], 'stage2_m_move_refusals'),
 ('MV6', 'toMargin counts the amount twice (I9)', [(TW, HELD_UP, '            p.held[t] = add(add(p.held[t], amount)?, amount)?;')], 'stage2_m_move_free'),
 ('MV7', 'toMargin writes a debt share (a build without debt)', [(TW, HELD_UP, HELD_UP + '\n            p.ds[t] = 1;')], 'stage2_m_move_free'),
 ('MV8', 'toMargin sends its amount in three transfers (I13)', [(TW, TO_MARGIN, TO_MARGIN.replace('amount,', 'amount - amount / 2 - amount / 4,') + '\n' + TO_MARGIN.replace('amount,', 'amount / 2,') + '\n' + TO_MARGIN.replace('amount,', 'amount / 4,'))], 'stage2_m_move_free'),
 ('MV9', 'a position that is all zero keeps its row', [(R, '                if now == Position::default() {\n                    self.w.del_position(account, market);\n                } else {\n                    self.w.put_position(&now.row(account, market));\n                }', '                self.w.put_position(&now.row(account, market));')], 'stage2_m_'),
 ('MV10', 'toMargin, toSpot, withdrawMargin run no clock step', [(TW, '    let mut act = Act::new(w, market)?;\n    let t = margin_token(act.open, &act.m, token)?;', '    let mut act = Act::quiet(w, market)?;\n    act.open = act.w.config2().open;\n    let t = margin_token(act.open, &act.m, token)?;')], 'stage2_m_move_free'),
 # ---- clock ("the average fed the price AFTER the block's first trade")
 ('CK1', 'clock: the average is fed the price AFTER the block\'s first trade', [
     (R, C2_LINE, '                let _ = (x, y, dt);\n                self.clock = c;\n                self.stepped = true;\n                return Ok(());'),
     (R, SAY_8, '        if self.stepped {\n            if self.now > self.clock.time {\n                let dt = self.now - self.clock.time;\n                self.clock = ClockRow { market: self.m.id, time: self.now, slow: math::slow_after(self.clock.slow, self.p.x, self.p.y, self.params.slowWindow, dt) };\n                self.w.put_clock(&self.clock);\n            }\n            self.w.emit(Event::ClockChanged(self.clock.clone()));\n        }')], 'stage2_clock'),
 ('CK2', 'clock: a gap between blocks counts as one second', [(R, '                let dt = now - c.time;', '                let dt = (now - c.time).min(1);')], 'stage2_clock_gaps'),
 ('CK3', 'poke does not step the clock', [(TW, '    Act::new(w, market)?.done()', '    Act::quiet(w, market)?.done()')], 'stage2_clock_average'),
 ('CK4', 'createMarket: the average starts at zero, not at the pool\'s price', [(R, '    let clock = ClockRow { market: id, time: now, slow: math::slow_at(p.x, p.y) };', '    let clock = ClockRow { market: id, time: now, slow: 0 };')], 'stage2_clock_average'),
 ('CK5', 'clockChanged is not said', [(R, SAY_8, SAY_8.replace('if self.stepped {', 'if false {'))], 'stage2_clock_average'),
 ('CK6', 'cancel, claim and cancelAll step the clock', [(R, '\n    let mut act = Act::quiet(w, market)?;', '\n    let mut act = Act::new(w, market)?;', 2)], 'the_actions_c1_leaves_out'),
 # ---- the fixed order of events, and who is sent them
 ('EV1', 'events: an action says clockChanged before paramsChanged', [(R, SAY_16 + '\n' + SAY_8, SAY_8 + '\n' + SAY_16)], 'stage2_params_set'),
 ('EV2', 'events: createMarket says clockChanged before paramsChanged', [(R, '    w.emit(Event::ParamsChanged(id, params));\n    w.emit(Event::ClockChanged(clock));', '    w.emit(Event::ClockChanged(clock));\n    w.emit(Event::ParamsChanged(id, params));')], 'stage2_clock_average'),
 ('EV3', 'positionChanged is sent to everybody', [(C, 'stream(&Audience::of(&[p.account.value]), ui::POSITION_CHANGED', 'stream(&Audience::Public, ui::POSITION_CHANGED')], 'stage2_m_credit'),
 # ---- band ("the band applied to level legs")
 ('B1', 'band: applied to level legs (a pool beyond the band stops the level leg too)', [
     (R, '                let d = l.left.min(g.r);\n                if d == 0 {', '                let d = if band.bounds() && !band.buy_fits(x, y, 1) { 0 } else { l.left.min(g.r) };\n                if d == 0 {'),
     (R, '                let d = l.left.min(math::max_base(g.r, p));', '                let d = if band.bounds() && !band.sell_fits(x, y, 1) { 0 } else { l.left.min(math::max_base(g.r, p)) };')], 'stage2_band_level_beyond'),
 ('B2', 'band: a buy\'s pool leg is not bounded', [(R, 'let dx = band.buy_leg(x, y, free);', 'let dx = free;')], 'stage2_band'),
 ('B3', 'band: a sell\'s pool leg is not bounded', [(R, 'let dx = band.sell_leg(x, y, free);', 'let dx = free;')], 'stage2_band'),
 ('B4', 'band: applied while the part BAND is closed', [(R, BAND_IF, '        if self.params.speedPpm == 0 {')], 'stage2_'),
 ('B5', 'band: a speed of 0 is a band of no width, not no band', [(R, BAND_IF, '        if self.open & part::BAND == 0 {')], 'stage2_band_speed_zero'),
 ('B6', 'band: the reference is the pool\'s own price, not the average', [(R, 'Band::of(self.p.x, self.p.y, self.clock.slow, self.params.speedPpm)', 'Band::of(self.p.x, self.p.y, math::slow_at(self.p.x, self.p.y), self.params.speedPpm)')], 'stage2_band'),
 ('B7', 'band: the conversion of an entry is not bounded', [(R, ' && band.sell_fits(x, y, dx));', ');'), (R, ' && band.buy_fits(x, y, dx));', ');')], 'stage2_band_enter_and_order'),
 ('B8', 'stopped: 3 is never said', [(R, '        } else if l.band_cut {\n            3', '        } else if false {\n            3')], 'stage2_band'),
 ('B9', 'band: the upper edge twice as far', [(M, 'rq as u128 * (PPM + self.speed as u128)) != Ordering::Greater', 'rq as u128 * (PPM + 2 * self.speed as u128)) != Ordering::Greater')], 'stage2_band'),
 ('B10', 'band: the lower edge twice as far', [(M, 'rq as u128 * PPM.saturating_sub(self.speed as u128)) != Ordering::Less', 'rq as u128 * PPM.saturating_sub(2 * self.speed as u128)) != Ordering::Less')], 'stage2_band'),
 ('I6', 'a buy from the pool costs the floor, not the ceiling (X * Y falls)', [(M, 'pub fn buy_cost(x: u64, y: u64, dx: u64) -> u128 {\n    mul_div_ceil64(y, dx, x - dx)', 'pub fn buy_cost(x: u64, y: u64, dx: u64) -> u128 {\n    mul_div_floor64(y, dx, x - dx)')], 'stage2_clock_gaps'),
 # ---- params ("accepting a maintenance cushion under 1.1 times the speed limit")
 ('PA1', 'params: a maintenance cushion under 1.1 times the speed limit is accepted', [(P, '            && (p.maintenanceMarginPpm - PPM) as u64 * 10 >= p.speedPpm as u64 * 11\n', '')], 'stage2_params_bad_each'),
 ('PA1u', 'the same, against the unit test of the defaults', [(P, '            && (p.maintenanceMarginPpm - PPM) as u64 * 10 >= p.speedPpm as u64 * 11\n', '')], 'the_defaults_are_accepted'),
 ('PA2', 'setParams: anybody may set a market\'s parameters', [(TW, '    if w.sender() != w.ex() {\n        return Err("not owner");\n    }\n    if market == 0 {', '    if false {\n        return Err("not owner");\n    }\n    if market == 0 {')], 'stage2_params_set'),
 ('PA3', 'setParams: the market\'s clock step runs with the NEW values', [(TW, '    let mut act = Act::new(w, market)?;\n    // `cover_levels_max`', '    if w.market(market).is_some() {\n        w.put_params(market, &params);\n    }\n    let mut act = Act::new(w, market)?;\n    // `cover_levels_max`')], 'stage2_params_set'),
 ('PA4', 'setParams(0): the defaults are not stored', [(TW, '        c.defaults = params;\n', '')], 'stage2_params_set'),
 ('PA5', 'a new market starts with the constant defaults, not the service\'s', [(R, '    let params = w.config2().defaults;', '    let params = MarginParams::DEFAULTS;')], 'stage2_params_set'),
 # ---- rule 20
 ('SO1', 'setOpen: anybody', [(TW, '    if w.sender() != w.ex() {\n        return Err("not owner");\n    }\n    if bits & !part::BUILT != 0 {', '    if false {\n        return Err("not owner");\n    }\n    if bits & !part::BUILT != 0 {')], 'set_open_is_exs'),
 ('SO2', 'setOpen: a part the build lacks can be opened', [(TW, '    if bits & !part::BUILT != 0 {\n        return Err("not built");', '    if false {\n        return Err("not built");')], 'set_open_is_exs'),
 ('SO3', 'setOpen: a part that is never cleared can be cleared', [(TW, '        || c.open & part::KEPT & !bits != 0;', '        || false;')], 'set_open_is_exs'),
 ('SO4', 'setOpen: the same value again says nothing', [(TW, '    c.open = bits;\n    w.put_config2(&c);', '    if c.open == bits {\n        return Ok(());\n    }\n    c.open = bits;\n    w.put_config2(&c);')], 'set_open_is_exs'),
 ('SO5', 'openChanged says every part is built', [(TW, 'built: part::BUILT, borrow_since', 'built: 1023, borrow_since')], 'set_open_is_exs'),
 ('SO5v', 'the same, against a vector', [(TW, 'built: part::BUILT, borrow_since', 'built: 1023, borrow_since')], 'stage2_m_credit_deposits'),
 ('SO6', 'the query marginOpen is the constant false', [(Q, 'margin_open: ex::tables::Config2Table::with_service(EX).get_index_pk().get(&()).is_some_and(|c| c.open & ex::params::part::MARGIN != 0) }', 'margin_open: false }')], 'set_open_is_exs'),
 ('SO7', 'the margin account\'s actions do not ask whether MARGIN is open', [(TW, '    if open & part::MARGIN == 0 {\n        return Err(MARGIN);\n    }\n    if token == m.base {', '    if false {\n        return Err(MARGIN);\n    }\n    if token == m.base {')], 'stage2_open_bits_closed_texts'),
 # ---- the upgrade from stage 1
 ('UP1', 'upgrade: two tables of stage 1 change places (a table moved to an index no table has does not build: the table macro refuses a gap)', [(L, '#[table(name = "TokenTable", index = 3)]', '#[table(name = "TokenTable", index = 4)]'), (L, '#[table(name = "LevelTable", index = 4)]', '#[table(name = "LevelTable", index = 3)]')], 'upgrade::'),
 ('UP2', 'upgrade: an old market gets the constant defaults, not the defaults as they stand', [(R, '                self.w.put_params(id, &config.defaults);\n                self.params_said = true;\n                config.defaults', '                self.w.put_params(id, &MarginParams::DEFAULTS);\n                self.params_said = true;\n                MarginParams::DEFAULTS')], 'upgrade::'),
 ('UP3', 'upgrade: an old market\'s average starts at zero', [(R, '            None => self.clock = ClockRow { market: id, time: now, slow: math::slow_at(x, y) },', '            None => self.clock = ClockRow { market: id, time: now, slow: 0 },')], 'upgrade::'),
 ('UP4', 'upgrade: exitPool reads atLeast in another order than stage 1 packs it', [(L, 'pub struct Pair {\n    pub base: u64,\n    pub quote: u64,\n}', 'pub struct Pair {\n    pub quote: u64,\n    pub base: u64,\n}')], 'upgrade::'),
 ('UP5', 'upgrade: an old market\'s parameters are written and not said (no event 16)', [(R, '                self.params_said = true;\n                config.defaults', '                config.defaults')], 'upgrade::'),
]

# ---- SUB-STAGE 2f (the exit queue), with two faults of 2a that the vectors do not catch (O4, T3: direct tests)
# and the stage 1 page (PG1).
FAULTS_2F = [
 # ---- the named faults of the families (vectors-2.md)
 ('Q1', 'exit-queue: paying by whole shares with no carried fraction', [(QU, '                q.qcarry = (num % den) as u64;', '                q.qcarry = 0;')], 'stage2_exit_queue'),
 ('Q2', 'exit-net: the entrant\'s shares that netted are minted to it again', [(R, NET, '        let netted = self.slice(Some(sh))?;\n        if netted > 0 {\n            self.w.mint(self.m.share_token, netted);\n            pay_person(self.w, self.m.share_token, &Address::own(self.ex), self.sender, netted, &leg);\n        }')], 'stage2_exit_net'),
 ('Q3', 'exit-claim: the retired shares are burnt at the slice, not at the claim', [(QU, RETIRE, '            let leg = Leg { w: "exit", mk: self.m.id, ..Default::default() };\n            send(self.w, self.m.share_token, &queue_row(self.ex, self.m.id), &Address::own(self.ex), retired, TERMS_OWN, &leg);\n            self.w.burn(self.m.share_token, retired);')], 'stage2_exit_claim'),
 ('Q4', 'rule 18 (b): the accumulator kept in 64 fraction bits', [(QU, STEP, '                let (step, rem) = (w(((pay as u128) << 64) / gen.qs).shl(QACC_BITS - 64), wide(&gen.rem[t]));')], 'stage2_exit_'),
 ('Q5', 'rule 18s: a slice\'s remainder dropped', [(QU, '                    (Some(acc), Some(rem)) => next[t] = (acc, rem),', '                    (Some(acc), Some(_)) => next[t] = (acc, Uint256::ZERO),')], 'stage2_exit_'),
 ('Q6', 'rule 18 (c): the bound of 2^112 stake units not looked at', [(QU, 'is_some_and(|u| u > 0 && gen.qs.checked_add(u).is_some_and(|s| s < QS_LIMIT))', 'is_some_and(|u| u > 0)')], 'stage2_exit_queue_bound'),
 ('Q7', 'rule 18 (d): a generation opened beyond exit_generations_max', [(QU, '                if q.live.len() as u32 >= self.params.exitGenerationsMax {', '                if false {')], 'stage2_exit_queue_busy'),
 ('Q8', 'rule 18s: a slice paid oldest first, not pro rata', [(QU, SPLIT, '        let mut parts: Vec<u64> = Vec::new();\n        let mut rest = n;\n        for g in &gens {\n            let k = rest.min(g.qr);\n            rest -= k;\n            parts.push(k);\n        }')], 'stage2_exit_'),
 ('Q9', 'rule 18s: the shares a slice cannot split given to the newest first', [(QU, '        for (i, g) in gens.iter().enumerate() {\n            if left > 0 && parts[i] < g.qr {', '        for (i, g) in gens.iter().enumerate().rev() {\n            if left > 0 && parts[i] < g.qr {')], 'stage2_exit_'),
 ('Q10', 'rule 18s: the shares a slice cannot split all given to the oldest', [(QU, LEFT, '        for (i, g) in gens.iter().enumerate() {\n            let k = left.min(g.qr - parts[i]);\n            parts[i] += k;\n            left -= k;\n        }')], 'stage2_exit_'),
 ('Q11', 'rule 18 (e): a row that moves is counted in both generations', [(QU, '                brings = add(shares, back)?;\n                old.qr -= back;', '                brings = add(shares, back)?;')], 'stage2_exit_'),
 ('Q12', 'rule 18b: a generation\'s rounding added to the reserves, not the pot', [(QU, SWEEP_POT, '        self.p.x = add(self.p.x, gen.due[0])?;\n        self.p.y = add(self.p.y, gen.due[1])?;')], 'stage2_exit_'),
 # ---- the model's other planted faults of rule 18
 ('Q13', '18s: the gap is not capped by exit_gap_cap', [(QU, 'self.now.saturating_sub(q.paid_at).min(self.params.exitGapCap)', 'self.now.saturating_sub(q.paid_at)')], 'stage2_exit_queue_gap_cap'),
 ('Q14', '18s: the slice is not cut to the pool\'s floors', [(QU, '        n = math::largest(n, |n| x - part(x, n) >= minx && y - part(y, n) >= math::MINY);', '        let _ = minx;')], 'stage2_exit_queue_floors'),
 ('Q15', '18 (f): units not pro rata (2^32 a share in every generation)', [(QU, '        let units = if gen.qs == 0 { Some((brings as u128) << 32) }', '        let units = if true { Some((brings as u128) << 32) }')], 'stage2_exit_'),
 ('Q16', '18b: a swept generation\'s rounding stays in EXITDUE', [(QU, '        q.due_base = q.due_base.checked_sub(gen.due[0]).ok_or(FAULT)?;\n        q.due_quote = q.due_quote.checked_sub(gen.due[1]).ok_or(FAULT)?;\n' + SWEEP_POT, '        let _ = q;')], 'stage2_exit_'),
 ('Q17', '18c: a cancel does not lower QR by the shares it returns', [(QU, '            gen.qr -= returned;\n', '')], 'stage2_exit_claim'),
 ('Q18', '18b: a claim does not write down what it paid', [(QU, '            e.taken[t] = had[t];\n            e.owed[t] = 0;\n', '')], 'stage2_exit_claim'),
 ('Q19', 'rule 21: the carried part of a share kept when exit_day changes', [(TW, '        act.drop_carry();', '        let _ = &act;')], 'stage2_exit_queue_carry_after_params'),
 ('Q20', 'event 12 says the shares that left, not the shares that wait', [(QU, 'self.w.emit(Event::QueueChanged { market, g, qr: a.1,', 'self.w.emit(Event::QueueChanged { market, g, qr: b.1.abs_diff(a.1),')], 'stage2_exit_'),
 # ---- what else the rules say
 ('Q21b', '4n: the entry\'s slice drops the part of a share the rate carried (qcarry)', [(QU, '            Some(shares) => (shares as u128).min(waiting) as u64,', '            Some(shares) => {\n                q.qcarry = 0;\n                (shares as u128).min(waiting) as u64\n            }')], 'an_entry_that_nets_keeps_the_part_of_a_share_the_rate_carried'),
 ('Q22', '4n: no slice at an entry', [(R, NET, '        let _ = sh;')], 'stage2_exit_net'),
 ('Q23', '18b: claimExit runs no clock step', [(QU, '    let mut act = Act::new(w, market)?;\n    act.claim_exit(cancel)?;', '    let mut act = Act::quiet(w, market)?;\n    act.params = act.w.params(market).unwrap_or(MarginParams::DEFAULTS);\n    act.claim_exit(cancel)?;')], 'stage2_exit_claim'),
 ('Q24', 'event 14 is sent to everybody', [(C, 'stream(&Audience::of(&[x.account.value]), ui::EXIT_CHANGED,', 'stream(&Audience::Public, ui::EXIT_CHANGED,')], 'stage2_exit_claim'),
 ('Q25', 'exitPool pays at once (rule 5) although QUEUE is open', [(R, '    if act.open & part::QUEUE != 0 {\n        act.exit_queued(shares)?;', '    if false {\n        act.exit_queued(shares)?;')], 'stage2_exit_queue_pin'),
 ('Q26', 'claimExit while QUEUE is closed is not answered `not open`', [(QU, '    if w.config2().open & part::QUEUE == 0 {\n        return Err(NOT_OPEN);\n    }\n', '')], 'stage2_open_bits_closed_texts'),
 ('Q27', '18b: the last exit row does not burn all that is retired', [(QU, '        if goes && q.rows == 1 {\n            // The market\'s last EXIT row: nothing retired stays behind it.\n            burn = q.retired;\n        }\n', '')], 'the_last_leaver_burns_every_retired_share'),
 ('Q28', '18b: `nothing to claim` is not answered', [(QU, '        if !goes && pays == [0, 0] && burn == 0 {\n            return Err("nothing to claim");\n        }\n', '')], 'stage2_exit_'),
 ('Q29', '18b: the burn counts what still waits rounded down', [(QU, 'w(e.stake).mul(w(gen.qr)).div_ceil(w(gen.qs))', 'w(e.stake).mul(w(gen.qr)).div_floor(w(gen.qs))')], 'stage2_exit_'),
 ('Q30', '18 (e): a row that moves leaves what it is owed in the old generation\'s due', [(QU, '                old.due[t] = old.due[t].checked_sub(e.owed[t]).ok_or(FAULT)?;', '                let _ = &old.due[t];')], 'stage2_exit_'),
 ('Q31', '18 (d): a first generation does not start the queue\'s clock (paid_at, qcarry)', [(QU, '                if q.live.is_empty() {\n                    q.paid_at = now;\n                    q.qcarry = 0;\n                }\n', '                let _ = now;\n')], 'stage2_exit_'),
 ('Q32', '18 (e): a further request always opens a new generation', [(QU, '        let stays = e.g != 0 && e.g == q.qg && newest.as_ref().is_some_and(|gen| takes(gen, shares));', '        let stays = false && newest.as_ref().is_some_and(|gen| takes(gen, shares));')], 'a_further_request_stays_in_the_generation_that_takes_joiners'),
 ('Q33', '18s: 18s pays at the pool\'s figures AFTER the generations before it', [(QU, '            let outs = [(part(x, k), part(fx, k)), (part(y, k), part(fy, k))];', '            let part = |a: u64, k: u64| math::mul_div_floor64(a, k, t - retired) as u64;\n            let outs = [(part(x - out[0], k), part(fx - out[1], k)), (part(y - out[2], k), part(fy - out[3], k))];')], 'every_generation_of_a_slice_is_paid_at_the_figures_before_the_slice'),
 ('Q34', '18: the request\'s shares stay in the spot row', [(QU, SHARES_IN, '        let _ = (ex, sender, &leg);\n        Ok(())')], 'stage2_exit_queue_pin'),
 ('Q35', '18c: the shares returned stay in shares_in', [(QU, '            e.shares_in = e.shares_in.saturating_sub(returned).max(e.burnt);\n', '')], 'stage2_exit_claim'),
 # ---- I13, the transfers of section 6
 ('Q36', 'I13: exitPool sends the shares in two transfers', [(QU, SHARES_IN, '        debit_spot(self.w, sender, self.m.share_token, &queue_row(ex, market), shares / 2, TERMS_QUEUE, &leg)?;\n        debit_spot(self.w, sender, self.m.share_token, &queue_row(ex, market), shares - shares / 2, TERMS_QUEUE, &leg)')], 'stage2_exit_queue_pin'),
 ('Q37', 'I13: claimExit sends the burn in two transfers', [(QU, BURN, BURN.replace('burn, TERMS_OWN', 'burn / 2, TERMS_OWN') + '\n' + BURN.replace('burn, TERMS_OWN', 'burn - burn / 2, TERMS_OWN'))], 'stage2_exit_claim'),
 ('Q38', 'I13: cancelExit returns the shares in two transfers', [(QU, BACK, BACK.replace('returned, &leg', 'returned / 2, &leg') + '\n' + BACK.replace('returned, &leg', 'returned - returned / 2, &leg'))], 'stage2_exit_claim_cancel'),
 # ---- the audit's own lines (bench.rs)
 ('Q39', 'audit: the stored list of live generations is not kept at a slice', [(QU, '            q.live = gens.iter().filter(|g| g.qr > 0).map(|g| g.g).collect();\n', '')], 'stage2_exit_'),
 ('Q40', 'audit: the queue\'s count of exit rows is not lowered', [(QU, '            q.rows -= 1;\n', '')], 'stage2_exit_claim'),
 ('Q41', 'audit: a row that goes leaves its stake in QS', [(QU, '            gen.qs = gen.qs.checked_sub(e.stake).ok_or(FAULT)?;\n            for t in 0..2 {\n                gen.rem[t]', '            for t in 0..2 {\n                gen.rem[t]')], 'stage2_exit_claim'),
 ('Q42', 'audit: a claim does not lower EXITDUE', [(QU, '        q.due_base = q.due_base.checked_sub(pays[0]).ok_or(FAULT)?;\n        q.due_quote = q.due_quote.checked_sub(pays[1]).ok_or(FAULT)?;\n        e.burnt += burn;', '        e.burnt += burn;')], 'stage2_exit_claim'),
 ('Q43', 'audit: a slice does not raise EXITDUE (I1\')', [(QU, '            (q.due_base, q.due_quote) = (due[0], due[1]);\n', '')], 'stage2_exit_queue_pin'),
 ('Q44', 'audit: a slice does not count the shares it retires (I5\')', [(QU, RETIRE, '            let _ = add(q.retired, retired)?;')], 'stage2_exit_queue_pin'),
 ('Q45', 'audit: a generation is removed while a row of it is left', [(QU, '            if gen.n == 0 {\n                self.drop_generation(gen.g);\n                self.sweep_gen(&mut q, &gen)?;', '            if gen.n <= 1 {\n                self.drop_generation(gen.g);')], 'stage2_exit_claim'),
 # ---- the final queries (driver2::stored)
 ('Q46', 'query: what an exit may claim leaves out what it brought along (exit_figures)', [(QU, '.0.checked_sub(e.taken_base)?.checked_add(e.owed_base)?;', '.0.checked_sub(e.taken_base)?;')], 'what_an_exit_may_claim_is_what_the_claim_pays'),
 ('Q47', 'query: the queue\'s row is written only when a share was retired', [(QU, '        if now != stored {\n            self.w.put_queue(&now);\n        }', '        if (now.retired, &now.live, now.rows, now.qg, now.due_base, now.due_quote) != (stored.retired, &stored.live, stored.rows, stored.qg, stored.due_base, stored.due_quote) {\n            self.w.put_queue(&now);\n        }')], 'stage2_exit_'),
 # ---- the upgrade, and the build's own parts
 ('Q48', 'upgrade: on an upgraded chain exitPool pays at once although QUEUE is open', [(R, '    if act.open & part::QUEUE != 0 {\n        act.exit_queued(shares)?;', '    if false {\n        act.exit_queued(shares)?;')], 'a_stage_1_chain_upgrades'),
 # ---- left of 2a and 2b: the two faults no test caught, and the stage 1 page
 ('O4', 'openMargin opens the other token\'s row too', [(TW, '        w.open_row(token, &at, TERMS_MARGIN);\n    }\n    Ok(())', '        w.open_row(token, &at, TERMS_MARGIN);\n    }\n    let other = if token == m.base { m.quote } else { m.base };\n    if !w.look(other, &at).exists {\n        w.open_row(other, &at, TERMS_MARGIN);\n    }\n    Ok(())')], 'direct2::'),
 ('T3', '9m: a margin take is checked against the SPOT row', [(R, '        if !self.margin {\n            let cost = Self::cost(buy, &l);', '        if true {\n            let cost = Self::cost(buy, &l);')], 'direct2::'),
 ('PG1', 'the stage 1 plugin takes an event it has no number for as configChanged', [(PL, '.max_levels },\n        _ => return None,', '.max_levels },\n        _ => Ev::ConfigChanged { max_levels: 1 },')], 'a_stage_1_picture_passes_over'),
]

FAULTS = FAULTS_2F + FAULTS_2AB

# NOT FAULTS: changes of the code that no input can tell from the code as it is. They are kept with the reason,
# so that nobody plants them again and reads a green run as a missing test. faults.py does not run them.
EQUIVALENT = [
 ('Q21', '4n: the entry\'s slice moves paid_at', [(QU, '            Some(shares) => (shares as u128).min(waiting) as u64,', '            Some(shares) => {\n                q.paid_at = self.now;\n                (shares as u128).min(waiting) as u64\n            }')],
  'WHY NOTHING CAN SHOW IT. The planted line sets `paid_at = now` in the entry\'s slice, after `slice` has '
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
RED_WITH_2F = ['Q%d' % i for i in range(1, 17)]
RED_BEFORE_2F = ['W1', 'W2', 'W3', 'W4', 'O1', 'O2', 'O3', 'CR1', 'CR2', 'CR3', 'T1', 'T2', 'T4', 'T5']
# `--todo`: the rest of 2f, then what of 2a and 2b never ran, then the 14 to run again.
TODO = ([f[0] for f in FAULTS_2F if f[0] not in RED_WITH_2F]
        + [f[0] for f in FAULTS_2AB if f[0] not in RED_BEFORE_2F]
        + RED_BEFORE_2F)
