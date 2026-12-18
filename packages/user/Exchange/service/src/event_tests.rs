//! What a client is sent: the events of each action, to whom, how many,
//! and that an owner who only follows events knows what its orders are
//! worth (the same figures the service pays and its queries answer).
use super::*;
use exchange_core::events::{position, Event};
use exchange_core::owner::Orders;

/// One emitted event: who it is sent to, and what it says.
pub(super) struct Sent {
    /// `None`: everybody.
    pub(super) readers: Option<Vec<AccountNumber>>,
    pub(super) event: Event,
    /// The packed arguments, as a subscriber gets them.
    bytes: Vec<u8>,
}

/// The exchange's streamed events of the blocks finished since the last
/// call, in the order emitted. The stored-only ones (candles, auction
/// work), which have no audience and reach nobody, are left out, and it is
/// checked that they name no reader.
pub(super) fn sent(chain: &Chain) -> Vec<Sent> {
    chain.finish_block();
    let mut out = vec![];
    for e in chain.take_events() {
        if e.service != crate::SERVICE {
            continue;
        }
        let (audience, body) = event_wire::unpack(&e.event).expect("a packed event");
        let (service, _, data) = event_wire::unpack_body(body).expect("an event's body");
        assert_eq!(service, crate::SERVICE.value);
        // A long event name does not read back from its number: the
        // shared crate's own table of numbers gives the name.
        let number = u64::from_le_bytes(data[..8].try_into().unwrap());
        let name = exchange_core::events::NUMBERS
            .iter()
            .find(|(_, n)| *n == number)
            .map(|(name, _)| name.to_string())
            .or_else(|| {
                // The stored events, which the shared crate does not know.
                [
                    "candle5s",
                    "candle15s",
                    "candle1m",
                    "candle1h",
                    "candle1d",
                    "auctionwork",
                ]
                .into_iter()
                .find(|name| MethodNumber::from(*name).value == number)
                .map(str::to_string)
            })
            .unwrap_or_else(|| MethodNumber::new(number).to_string());
        let args = &data[8..];
        let Some(event) = Event::unpack(&name, args) else {
            assert!(
                name.starts_with("candle") || name == "auctionwork",
                "an event the shared crate does not know: {name}"
            );
            assert_eq!(
                audience,
                event_wire::Audience::Accounts(vec![]),
                "{name} is stored and sent to nobody"
            );
            continue;
        };
        // The audience the node acts on is the event's first argument.
        let readers = match &audience {
            event_wire::Audience::Public => {
                assert!(event.audience().everyone && event.audience().readers.is_empty());
                None
            }
            event_wire::Audience::Accounts(list) => {
                assert!(!event.audience().everyone);
                assert_eq!(&event.audience().readers, list);
                assert!(!list.is_empty(), "{name} is sent to nobody");
                Some(list.iter().map(|a| AccountNumber::new(*a)).collect())
            }
        };
        assert!(args.len() <= 2040, "{name}: {} bytes", args.len());
        out.push(Sent {
            readers,
            event,
            bytes: args.to_vec(),
        });
    }
    out
}

fn names(events: &[Sent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|s| match s.event {
            Event::MarketChanged(_) => "marketChanged",
            Event::MarketCreated(_) => "marketCreated",
            Event::LevelsChanged(_) => "levelsChanged",
            Event::Traded(_) => "traded",
            Event::Liquidated(_) => "liquidated",
            Event::StopTraded(_) => "stoptraded",
            Event::StopBatch(_) => "stopBatch",
            Event::PositionChanged(_) => "positionChanged",
            Event::FundsMoved(_) => "fundsMoved",
            Event::Activity(_) => "activity",
        })
        .collect()
}

/// No event that everybody is sent names an account: none of the bytes of
/// its arguments is the number of any account the test knows.
fn names_nobody(events: &[Sent]) {
    let accounts = [
        account!("issuer"),
        account!("lp"),
        account!("alice"),
        account!("bob"),
        account!("lender"),
        account!("trader"),
    ];
    for s in events.iter().filter(|s| s.readers.is_none()) {
        for account in accounts {
            let needle = account.value.to_le_bytes();
            assert!(
                !s.bytes.windows(8).any(|w| w == needle),
                "a public event names {account}: {:?}",
                s.event
            );
        }
    }
}

fn own_order(
    chain: &Chain,
    owner: AccountNumber,
    market: u64,
    bid: bool,
    price: u64,
) -> (u64, u64) {
    let p = chain
        .open::<_, MakerTable>()
        .get_index_pk()
        .get(&(owner, market, bid, price))
        .unwrap();
    let g = chain
        .open::<_, PoolTable>()
        .get_index_pk()
        .get(&p.generation)
        .unwrap();
    (
        (p.shares as u128 * g.outgoing as u128 / g.shares as u128) as u64,
        ((p.shares as u128 * g.index.get() - p.debt.get()) / Q) as u64,
    )
}

#[psibase::test_case(packages("Exchange"))]
fn an_actions_events_go_once_to_whom_they_concern_and_an_owner_follows_its_orders(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    // The fixture's `create`: the market, its first state, the creator's
    // shares and what it paid in, each once.
    let made = sent(&chain);
    assert_eq!(
        names(&made),
        [
            "marketCreated",
            "positionChanged",
            "fundsMoved",
            "marketChanged",
            "activity"
        ]
    );
    names_nobody(&made);
    assert_eq!(made[1].readers, Some(vec![account!("lp")]));
    let Event::FundsMoved(funds) = &made[2].event else {
        unreachable!()
    };
    assert_eq!(funds.moves.len(), 2);
    assert!(funds.moves.iter().all(|m| m.added == 0 && m.taken > 0));

    // What each of the two makers knows from events alone.
    let mut hers = Orders::default();
    let mut his = Orders::default();
    let mut follow = |events: &[Sent], hers: &mut Orders, his: &mut Orders| {
        for s in events {
            let for_her = s.readers.as_ref().map_or(true, |r| r.contains(&alice));
            let for_him = s.readers.as_ref().map_or(true, |r| r.contains(&bob));
            if for_her {
                hers.apply(&s.event);
            }
            if for_him {
                his.apply(&s.event);
            }
        }
    };

    // A resting order: its owner's row and funds to the owner alone, the
    // level to everybody, and no market event (the relay did not move).
    Wrapper::push_from(&chain, alice)
        .limit(f.market, true, 90, 900_007)
        .get()?;
    let posted = sent(&chain);
    assert_eq!(
        names(&posted),
        ["positionChanged", "fundsMoved", "levelsChanged", "activity"]
    );
    assert_eq!(posted[0].readers, Some(vec![alice]));
    assert_eq!(posted[1].readers, Some(vec![alice]));
    assert_eq!(posted[2].readers, None);
    let Event::PositionChanged(row) = &posted[0].event else {
        unreachable!()
    };
    assert_eq!(
        (row.kind, row.market, row.side, row.key, row.gone),
        (position::ORDER, f.market, true, 90, false)
    );
    let Event::FundsMoved(funds) = &posted[1].event else {
        unreachable!()
    };
    assert_eq!(funds.moves.len(), 1);
    assert_eq!(
        (
            funds.moves[0].token,
            funds.moves[0].taken,
            funds.moves[0].added
        ),
        (f.quote, 900_007, 0)
    );
    names_nobody(&posted);
    follow(&posted, &mut hers, &mut his);

    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 450_003)
        .get()?;
    let joined = sent(&chain);
    assert_eq!(joined[0].readers, Some(vec![bob]));
    follow(&joined, &mut hers, &mut his);

    // A taker sells into the level: ONE market event, the level once, the
    // execution, the taker's funds; nothing to or about either maker.
    let (used, got, _) = Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 60_000, 0, 64)
        .get()?;
    let filled = sent(&chain);
    assert_eq!(
        names(&filled),
        [
            "fundsMoved",
            "traded",
            "levelsChanged",
            "marketChanged",
            "activity"
        ]
    );
    assert_eq!(filled[0].readers, Some(vec![trader]));
    let Event::FundsMoved(funds) = &filled[0].event else {
        unreachable!()
    };
    let mut moves = funds.moves.clone();
    moves.sort_by_key(|m| m.token);
    let mut expected = vec![(f.base, 0, used), (f.quote, got, 0)];
    expected.sort();
    assert_eq!(
        moves
            .iter()
            .map(|m| (m.token, m.added, m.taken))
            .collect::<Vec<_>>(),
        expected
    );
    let Event::Traded(t) = &filled[1].event else {
        unreachable!()
    };
    assert_eq!(
        (t.market, t.sell_base, t.input, t.output),
        (f.market, true, used, got)
    );
    assert!(t.time > 0);
    let Event::LevelsChanged(l) = &filled[2].event else {
        unreachable!()
    };
    assert_eq!(l.levels.len(), 1);
    names_nobody(&filled);
    follow(&filled, &mut hers, &mut his);

    // What each maker's picture says is what the tables say: the figures
    // the service would pay, computed by the one shared crate.
    for (orders, owner) in [(&hers, alice), (&his, bob)] {
        let worth = orders
            .worth(f.market, true, 90)
            .expect("the level is known");
        assert_eq!(
            (worth.remaining, worth.proceeds),
            own_order(&chain, owner, f.market, true, 90)
        );
        assert!(worth.proceeds > 0 && worth.active);
    }

    // And what the service then pays is exactly that.
    let told = hers.worth(f.market, true, 90).unwrap();
    let paid = Wrapper::push_from(&chain, alice)
        .settle(f.market, true, 90)
        .get()?;
    assert_eq!(paid, told.proceeds);
    let settled = sent(&chain);
    assert_eq!(
        names(&settled),
        ["positionChanged", "fundsMoved", "activity"]
    );
    follow(&settled, &mut hers, &mut his);
    assert_eq!(hers.worth(f.market, true, 90).unwrap().proceeds, 0);
    let told = his.worth(f.market, true, 90).unwrap();
    let (refund, paid) = Wrapper::push_from(&chain, bob)
        .cancel(f.market, true, 90)
        .get()?;
    assert_eq!((refund, paid), (told.remaining, told.proceeds));
    let cancelled = sent(&chain);
    assert_eq!(
        names(&cancelled),
        ["positionChanged", "fundsMoved", "levelsChanged", "activity"]
    );
    let Event::PositionChanged(row) = &cancelled[0].event else {
        unreachable!()
    };
    assert!(row.gone);
    follow(&cancelled, &mut hers, &mut his);
    assert!(his.orders.is_empty() && his.levels.is_empty());
    // Her picture followed his leaving the level she is still at.
    let worth = hers.worth(f.market, true, 90).unwrap();
    assert_eq!(
        (worth.remaining, worth.proceeds),
        own_order(&chain, alice, f.market, true, 90)
    );

    // A refused action leaves no event.
    assert!(Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 1000, 1_000_000_000, 16)
        .trace
        .error
        .is_some());
    assert!(sent(&chain).is_empty());
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn a_market_order_tells_each_level_once_in_records_of_at_most_thirty_six(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let market = Wrapper::push_from(&chain, account!("lp"))
        .create(f.base, f.quote, 1_000_000, 100_000_000, 100, 1)
        .get()?;
    let maker = Wrapper::push_from(&chain, account!("alice"));
    for i in 0..80_u64 {
        maker.limit(market, false, 10_001 + i, 100).get()?;
    }
    sent(&chain);
    Wrapper::push_from(&chain, account!("trader"))
        .trade(market, false, 3_000_000, 0, 256)
        .get()?;
    let events = sent(&chain);
    assert_eq!(
        names(&events),
        [
            "fundsMoved",
            "traded",
            "levelsChanged",
            "levelsChanged",
            "levelsChanged",
            "marketChanged",
            "activity"
        ]
    );
    let mut seen = std::collections::BTreeSet::new();
    for s in &events {
        if let Event::LevelsChanged(l) = &s.event {
            assert!(l.levels.len() <= exchange_core::events::MAX_LEVELS);
            for level in &l.levels {
                assert!(seen.insert(level.generation), "a level told twice");
                assert!(!level.active && level.outgoing == 0);
            }
        }
    }
    assert_eq!(seen.len(), 80);
    names_nobody(&events);
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn loans_stops_lending_and_liquidity_tell_their_owner_and_claims_match_the_shared_arithmetic(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, lender, trader) = (account!("alice"), account!("lender"), account!("trader"));
    sent(&chain);
    Wrapper::push_from(&chain, lender)
        .lend(f.market, false, 100_000_000)
        .get()?;
    let lent = sent(&chain);
    assert_eq!(
        names(&lent),
        ["positionChanged", "fundsMoved", "marketChanged", "activity"]
    );
    let Event::PositionChanged(p) = &lent[0].event else {
        unreachable!()
    };
    assert_eq!(
        (p.kind, p.side, p.a),
        (position::LENDER, false, 100_000_000)
    );
    assert_eq!(lent[0].readers, Some(vec![lender]));

    Wrapper::push_from(&chain, alice)
        .borrow(f.market, true, 80, 107)
        .get()?;
    let borrowed = sent(&chain);
    assert_eq!(
        names(&borrowed),
        ["positionChanged", "fundsMoved", "marketChanged", "activity"]
    );
    let Event::PositionChanged(loan) = &borrowed[0].event else {
        unreachable!()
    };
    assert_eq!(
        (loan.kind, loan.side, loan.key, loan.a),
        (position::LOAN, true, 80, 107)
    );

    let stop = Wrapper::push_from(&chain, alice)
        .stop(f.market, true, 95, 10_003)
        .get()?;
    let armed = sent(&chain);
    // Arming a stop tells its owner and nobody else: nothing public.
    assert_eq!(names(&armed), ["positionChanged", "fundsMoved", "activity"]);
    assert!(armed.iter().all(|s| s.readers == Some(vec![alice])));
    let Event::PositionChanged(p) = &armed[0].event else {
        unreachable!()
    };
    assert_eq!(
        (p.kind, p.key, p.a, p.side),
        (position::STOP, stop, 10_003, true)
    );

    // A sale that triggers the stop and liquidates the cohort.
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 500_000, 0, 256)
        .get()?;
    let cascade = sent(&chain);
    names_nobody(&cascade);
    assert_eq!(
        names(&cascade)
            .iter()
            .filter(|n| **n == "marketChanged")
            .count(),
        1
    );
    assert!(
        !names(&cascade).contains(&"positionChanged"),
        "nobody's row was written"
    );
    let batch = cascade
        .iter()
        .find_map(|s| match &s.event {
            Event::StopBatch(b) if b.generation == stop => Some(b.clone()),
            _ => None,
        })
        .expect("the stop's batch");
    let liquidated = cascade
        .iter()
        .find_map(|s| match &s.event {
            Event::Liquidated(l) if l.long && l.price == 80 => Some(l.clone()),
            _ => None,
        })
        .expect("the cohort's liquidation");
    assert_eq!(liquidated.units, 107);
    // What the owner computes from the two public events and its own rows
    // is what the service pays.
    let expected_stop = exchange_core::claims::stop_claim(
        10_003,
        batch.refund_total,
        batch.output_total,
        batch.input_total,
    );
    assert_eq!(
        Wrapper::push_from(&chain, alice).claimstop(stop).get()?,
        expected_stop
    );
    let expected_loan =
        exchange_core::claims::loan_claim(107, liquidated.surplus, liquidated.units);
    assert_eq!(
        Wrapper::push_from(&chain, alice)
            .claim(f.market, true, 80)
            .get()?,
        expected_loan
    );
    let claimed = sent(&chain);
    assert_eq!(
        names(&claimed)
            .iter()
            .filter(|n| **n == "positionChanged")
            .count(),
        2
    );
    assert!(claimed.iter().all(|s| match &s.event {
        Event::PositionChanged(p) => p.gone,
        Event::FundsMoved(_) | Event::Activity(_) => true,
        _ => false,
    }));
    audit(&chain);
    Ok(())
}
