//! Amendment 15 with its Notes 1 to 3: pages of orders, the turn, the
//! minimum collect, the collect a shortage asks for, the cap, cancel and
//! claim in the sender's pages, `cancelAll`. Every step is held to the
//! second implementation (result, events with the collects' first and in
//! order, every query, the holding); what is asserted here besides is
//! what the standard fixes for the case, written out.

use super::*;

const X0: u64 = 1_000_000_000;
const Y0: u64 = 100_000_000_000;

/// The price `steps` grid steps from the pool's first price.
fn px(steps: i32) -> Px {
    near(X0, Y0, steps)
}

/// The events of the action last checked, shortly and in order:
/// `order <id> <taken> <open>`, `balance <token> <amount>`,
/// `activity <kind> <market> <base> <quote> <order>`, `level <generation> <open>`,
/// or the event's name.
fn brief(w: &World) -> Vec<String> {
    w.last
        .iter()
        .map(|e| {
            let f: Vec<&str> = e.split(' ').collect();
            match f[0] {
                "orderChanged" => format!("order {} {} {}", f[3], f[11], f[12]),
                "balanceChanged" => format!("balance {} {}", f[3], f[4]),
                "activity" => format!("activity {} {} {} {} {}", f[4], f[3], f[7], f[8], f[10]),
                "levelChanged" => format!("level {} {}", f[6], f[10]),
                name => name.to_string(),
            }
        })
        .collect()
}

/// The rows of an account's pages: (page number, the row's size).
fn page_rows(w: &World, a: AccountNumber) -> Vec<(u8, usize)> {
    let mut prefix = crate::store::SERVICE_KEY.to_vec();
    prefix.push(crate::store::PAGE);
    prefix.extend(a.value.to_be_bytes());
    w.chain.database_rows(DbId::Service).into_iter().filter(|(k, _)| k.starts_with(&prefix)).filter(|(k, _)| k.len() > prefix.len()).map(|(k, size)| (k[prefix.len()], size)).collect()
}

/// What storage counts for the account's pages.
fn page_storage(w: &World, a: AccountNumber) -> u64 {
    page_rows(w, a).iter().map(|(_, size)| psibase::storage_cost(18, *size as u64)).sum()
}

/// Sets the account's stored balance of a token to `to` (by a withdrawal
/// or a deposit, each of which collects a page: call it before fills).
fn set_balance(w: &mut World, a: AccountNumber, token: u32, to: u64) {
    let has = w.model.bal(a.value, token);
    if has > to {
        w.withdraw(a, token, has - to).unwrap();
    } else if has < to {
        w.deposit(a, token, to - has).unwrap();
    }
    assert_eq!(w.model.bal(a.value, token), to);
    w.events();
}

/// Brings the account's NEXT page (M1) to `to` by actions that need
/// nothing: each collects one page and moves the turn.
fn turn_to(w: &mut World, a: AccountNumber, token: u32, to: usize) {
    let mut guard = 0;
    while w.model.next_of(a.value) != Some(to) {
        w.deposit(a, token, 1).unwrap();
        guard += 1;
        assert!(guard < 9);
    }
    w.events();
}

/// A buy by `taker` that brings the pool to the ask level at `p` and
/// takes `part` of what the level has (all of it for `u64::MAX`).
fn fill(w: &mut World, taker: AccountNumber, market: u32, p: Px, part: u64) {
    let level = w.model.markets[market as usize - 1].levels[&(1, p)].last().unwrap().r;
    let (all, _, _, _) = w.model.clone().take(taker.value, market, 0, 400_000_000, Some(p), false).unwrap();
    let amount = all - level + part.min(level);
    let r = w.take(taker, market, 0, amount, Some(p), false).unwrap();
    assert_eq!(r.base, amount);
    w.events();
}

/// A market, and alice with `orders` asks of 100,000 in it, placed in
/// turn: the order's place in the account (0, 1, ..) decides its level
/// by `step`. Her orders by page.
fn asks(w: &mut World, market: u32, orders: usize, step: impl Fn(usize) -> i32) -> Vec<Vec<u64>> {
    let alice = w.accounts[0];
    for i in 0..orders {
        w.place(alice, market, 1, px(step(i)), 100_000).unwrap();
    }
    w.events();
    w.model.pages[&alice.value].to_vec()
}

fn world(chain: Chain, tokens: usize) -> World {
    let mut w = funded(chain, tokens, 3);
    let carol = w.accounts[2];
    assert_eq!(w.create(carol, w.tokens[0], w.tokens[1], X0, Y0), Ok(1));
    w.events();
    w
}

fn ids(w: &World, a: AccountNumber) -> Vec<Vec<u64>> {
    w.model.pages.get(&a.value).map(|p| p.to_vec()).unwrap_or_default()
}

/// P1: the 33rd order goes into page 1; a page left empty is deleted;
/// a hole at page 0 is refilled before page 2 gets another; `Order.page`.
/// P6: `cancelAll(market)` cancels that market's orders only and settles
/// no other; its entries and events per order; `cancelAll(0)`.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn pages_fill_lowest_first_and_cancel_all(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1, t2] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    assert_eq!(w.create(carol, t2, t1, X0, Y0), Ok(2));
    w.events();
    // 32 orders in market 2 (page 0), then 38 in market 1 (page 1 and 6 of page 2),
    // then two more in market 2 (page 2). All at one price in each market.
    for _ in 0..32 {
        w.place(alice, 2, 1, px(2), 100_000).unwrap();
    }
    w.events();
    assert_eq!(page_rows(&w, alice).len(), 1, "32 orders: one row");
    let first_of_page_1 = step!(w, "the 33rd order", w.place(alice, 1, 1, px(2), 100_000).unwrap());
    assert_eq!(w.model.page_of(first_of_page_1), 1);
    assert_eq!(page_rows(&w, alice).iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1]);
    for _ in 0..37 {
        w.place(alice, 1, 1, px(2), 100_000).unwrap();
    }
    let a = w.place(alice, 2, 1, px(2), 100_000).unwrap();
    let b = w.place(alice, 2, 1, px(2), 100_000).unwrap();
    w.events();
    w.audit("72 orders");
    let pages = ids(&w, alice);
    assert_eq!([pages[0].len(), pages[1].len(), pages[2].len(), pages[3].len()], [32, 32, 8, 0]);
    assert_eq!((w.model.page_of(a), w.model.page_of(b)), (2, 2));
    // The query's `page`, by itself (the audit compares it for every order).
    let got = answer(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ orders(market: 2) {{ nodes {{ id page }} }} }} }}"))["me"]["orders"]["nodes"].clone();
    assert_eq!(got.as_array().unwrap().len(), 34);
    assert_eq!((&got[0], &got[31], &got[32], &got[33]), (&json!({"id": pages[0][0], "page": 0}), &json!({"id": pages[0][31], "page": 0}), &json!({"id": a, "page": 2}), &json!({"id": b, "page": 2})));

    // Both levels are filled in part: every order has something to claim.
    fill(&mut w, bob, 1, px(2), 1_000_000);
    fill(&mut w, bob, 2, px(2), 1_000_000);
    let owed_before = (w.owed(alice, t1), w.model.figures(pages[2][0]).1);
    assert!(owed_before.1 > 0);
    let (quote, base, other) = (w.model.bal(alice.value, t1), w.model.bal(alice.value, t0), w.model.bal(alice.value, t2));
    let turn = w.model.turn[&alice.value];

    // cancelAll(2): the 34 orders of market 2, page 0 then page 2, in order of id;
    // nothing else of page 2 is settled; the turn does not move; no page is collected.
    let named: Vec<u64> = pages[0].iter().chain([a, b].iter()).copied().collect();
    let earned: Vec<u64> = named.iter().map(|id| w.model.figures(*id).1).collect();
    let left: u64 = named.iter().map(|id| w.model.figures(*id).0).sum();
    step!(w, "cancelAll(2)", w.cancel_all(alice, 2).unwrap());
    let got = brief(&w);
    // Per order, in page order then by id: its `orderChanged` (gone) and its entry
    // (kind 6, market 2, what was paid, the id). What is left of an order is the
    // floor of its share at its turn: within an atom an order of the sum before.
    let mut paid_base = 0;
    for (i, id) in named.iter().enumerate() {
        assert_eq!(got[2 * i], format!("order {id} {} false", earned[i]));
        let entry: Vec<&str> = got[2 * i + 1].split(' ').collect();
        assert_eq!((entry[..3].join(" "), entry[4], entry[5]), ("activity 6 2".to_string(), earned[i].to_string().as_str(), id.to_string().as_str()));
        paid_base += entry[3].parse::<u64>().unwrap();
    }
    assert!(paid_base >= left && paid_base <= left + 34);
    // One `levelChanged` for the level (34 of its orders went), `balanceChanged` once per token.
    assert_eq!(got[68], "level 0 true");
    let mut tail = got[69..].to_vec();
    tail.sort();
    let mut want_tail = vec![format!("balance {t2} {}", other + paid_base), format!("balance {t1} {}", quote + earned.iter().sum::<u64>())];
    want_tail.sort();
    assert_eq!(tail, want_tail);
    assert_eq!(w.model.bal(alice.value, t0), base);
    assert_eq!(w.model.turn[&alice.value], turn, "cancelAll does not move the turn");
    assert!(w.model.collected.is_empty());
    // The other orders of page 2 were not settled: what they can claim is what it was.
    assert_eq!(w.model.figures(pages[2][0]).1, owed_before.1);
    let pages = ids(&w, alice);
    assert_eq!([pages[0].len(), pages[1].len(), pages[2].len()], [0, 32, 6]);
    // Page 0 is deleted.
    assert_eq!(page_rows(&w, alice).iter().map(|r| r.0).collect::<Vec<_>>(), [1, 2]);

    // A new order goes to the hole at page 0, not to page 2, which has room too.
    let c = step!(w, "a place after the hole", w.place(alice, 1, 1, px(3), 100_000).unwrap());
    assert_eq!(w.model.page_of(c), 0);
    assert_eq!(page_rows(&w, alice).iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2]);
    // (That place's minimum collect took the page at the turn.)
    assert_eq!(w.model.collected, [if turn == 0 { 1 } else { turn }]);

    // cancelAll of a market the account has nothing in; of a market that is none.
    step!(w, "cancelAll(2) again", refused(w.cancel_all(alice, 2), "nothing done"));
    step!(w, "cancelAll(7)", refused(w.cancel_all(alice, 7), "no market"));
    // cancelAll(0): everything, page by page; the account has no row left.
    let all: Vec<u64> = ids(&w, alice).concat();
    step!(w, "cancelAll(0)", w.cancel_all(alice, 0).unwrap());
    let got = brief(&w);
    let cancelled: Vec<String> = got.iter().filter(|e| e.starts_with("activity 6 ")).map(|e| e.rsplit(' ').next().unwrap().to_string()).collect();
    assert_eq!(cancelled, all.iter().map(|id| id.to_string()).collect::<Vec<_>>(), "in page order, then by id");
    assert_eq!(got.iter().filter(|e| e.starts_with("order ")).count(), 39);
    assert_eq!(got.iter().filter(|e| e.starts_with("balance ")).count(), 2);
    // Two levels in market 1 (38 orders at one price, 1 at another): one event each.
    assert_eq!(got.iter().filter(|e| e.starts_with("level ")).count(), 2);
    assert!(w.model.orders.is_empty() && page_rows(&w, alice).is_empty());
    step!(w, "cancelAll(0) of nothing", refused(w.cancel_all(alice, 0), "nothing done"));
    // The next order is in page 0 again.
    let d = step!(w, "a place into no page", w.place(alice, 1, 1, px(3), 100_000).unwrap());
    assert_eq!(w.model.page_of(d), 0);
    w.audit_lists("pages and cancelAll");
    Ok(())
}

/// M1, M2: every action but `cancelAll` collects the sender's next page,
/// one page, also when it needs no funds; the turn goes on from 7 to 0;
/// every page is reached within eight actions. P8: `balanceChanged` once
/// per token with the final balance. P3: a shortage collects page after
/// page in the turn's order, and no more than it needs; short after
/// every page: refused, and nothing has changed.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn the_turn_and_the_collect_a_shortage_asks_for(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 2);
    let [alice, bob, _carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    // 256 asks, all on one level: a fill pays every page.
    let pages = asks(&mut w, 1, 256, |_| 2);
    assert!(pages.iter().all(|p| p.len() == 32));
    w.audit("256 orders");
    let rows = page_rows(&w, alice);
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7]);
    println!("eight full pages of orders nothing has filled: rows {rows:?}, counted {}", page_storage(&w, alice));
    turn_to(&mut w, alice, t0, 5);
    fill(&mut w, bob, 1, px(2), 1_000_000);

    // Eight actions that need no funds, of every kind: each collects one
    // page, in the turn's order 5, 6, 7, 0, 1, 2, 3, 4.
    let earned = |w: &World, page: &Vec<u64>| -> Vec<(u64, u64)> { page.iter().map(|id| (*id, w.model.figures(*id).1)).collect() };
    for (i, p) in [5usize, 6, 7, 0, 1, 2, 3, 4].into_iter().enumerate() {
        let due = earned(&w, &pages[p]);
        assert!(due.iter().all(|d| d.1 > 0));
        let quote = w.model.bal(alice.value, t1);
        let before = page_rows(&w, alice);
        let what = format!("action {i}, page {p}");
        match i {
            0 => step!(w, &what, w.withdraw(alice, t0, 1).unwrap()),
            1 => step!(w, &what, w.deposit(alice, t0, 1).unwrap()),
            2 => step!(w, &what, w.join(alice, 1, 1_000).unwrap()),
            3 => step!(w, &what, w.leave(alice, 1, 1_000).unwrap()),
            4 => step!(w, &what, w.take(alice, 1, 1, 1_000, None, false).map(|_| ()).unwrap()),
            // (A claim of an order of ANOTHER page: its own collect is a second one, below.)
            5 => step!(w, &what, w.claim(alice, pages[p][3]).unwrap()),
            6 => step!(w, &what, w.cancel(alice, pages[0][0]).unwrap()),
            _ => step!(w, &what, w.take(alice, 1, 0, 1_000, None, false).map(|_| ()).unwrap()),
        };
        assert_eq!(w.model.collected, [p], "{what}");
        let got = brief(&w);
        // The collect's events first: the page's 32 orders by id, each with its new `taken`.
        let want: Vec<String> = due.iter().map(|(id, e)| format!("order {id} {e} true")).collect();
        assert_eq!(got[..32], want[..], "{what}");
        // No other order of the account is told of, but the one a cancel removes.
        assert_eq!(got.iter().filter(|e| e.starts_with("order ")).count(), if i == 6 { 33 } else { 32 }, "{what}");
        // `balanceChanged` once per token, with the final balance.
        let of_quote: Vec<&String> = got.iter().filter(|e| e.starts_with(&format!("balance {t1} "))).collect();
        assert_eq!(of_quote, [&format!("balance {t1} {}", w.model.bal(alice.value, t1))], "{what}");
        assert!(got.iter().filter(|e| e.starts_with(&format!("balance {t0} "))).count() <= 1);
        if i == 0 {
            assert_eq!(w.model.bal(alice.value, t1), quote + due.iter().map(|d| d.1).sum::<u64>());
        }
        // Only the collected page's row changed (and page 0's, by the cancel).
        let after = page_rows(&w, alice);
        for (old, new) in before.iter().zip(&after) {
            assert!(old == new || old.0 as usize == p || (i == 6 && old.0 == 0), "{what}: row {old:?} became {new:?}");
        }
        assert_eq!(w.model.turn[&alice.value], (p + 1) % 8);
    }
    // The claim above named an order of the page the turn stood at: no second collect, and
    // its entry carries what the action paid for it. Now nothing is owed: an action
    // collects its page and changes nothing in it; the page's row is not written.
    assert_eq!(w.owed(alice, t1), 0);
    let before = page_rows(&w, alice);
    step!(w, "a withdrawal with nothing to collect", w.withdraw(alice, t0, 1).unwrap());
    assert_eq!(brief(&w), [format!("balance {t0} {}", w.model.bal(alice.value, t0)), format!("activity 1 0 0 0 0")]);
    assert_eq!(page_rows(&w, alice), before);
    assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![5], 6));

    // A SHORTAGE. The stored quote is brought to 0 (two actions: pages 6 and 7), the
    // level is filled again: every page owes. The turn stands at 0.
    set_balance(&mut w, alice, t1, 0);
    turn_to(&mut w, alice, t0, 2);
    fill(&mut w, bob, 1, px(2), 1_000_000);
    let owed: Vec<u64> = (0..8).map(|p| ids(&w, alice)[p].iter().map(|id| w.model.figures(*id).1).sum()).collect();
    let total: u64 = owed.iter().sum();
    assert_eq!(total, w.owed(alice, t1));
    let pages = ids(&w, alice);
    // One atom more than everything: refused after all eight pages, and nothing has changed.
    let rows = page_rows(&w, alice);
    step!(w, "a withdrawal of one atom too much", refused(w.withdraw(alice, t1, total + 1), "insufficient balance"));
    assert!(w.last.is_empty());
    assert_eq!((page_rows(&w, alice), w.model.turn[&alice.value], w.owed(alice, t1)), (rows, 2, total));
    // What pages 2 and 3 owe, less one atom: page 2 (the minimum) and page 3, no more.
    step!(w, "a withdrawal two pages cover", w.withdraw(alice, t1, owed[2] + owed[3] - 1).unwrap());
    assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![2, 3], 4));
    let got = brief(&w);
    let want: Vec<String> = pages[2].iter().chain(pages[3].iter()).map(|id| format!("order {id} {} true", w.model.orders[id].taken)).collect();
    assert_eq!(got[..64], want[..]);
    assert_eq!(got[64..], [format!("balance {t1} 1"), format!("activity 1 0 0 0 0")]);
    // One atom more than the first page owes: the turn's page and the next.
    // Exactly everything that is left, from turn 4: 4, 5, 6, 7, 0, 1, each once; the two
    // collected before owe nothing and are not reached (the balance covers before them).
    let rest = w.owed(alice, t1) + 1;
    step!(w, "a withdrawal of exactly the balance and everything owed", w.withdraw(alice, t1, rest).unwrap());
    assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![4, 5, 6, 7, 0, 1], 2));
    let got = brief(&w);
    let order: Vec<u64> = [4usize, 5, 6, 7, 0, 1].iter().flat_map(|p| pages[*p].clone()).collect();
    assert_eq!(got[..order.len()].iter().map(|e| e.split(' ').nth(1).unwrap().parse::<u64>().unwrap()).collect::<Vec<_>>(), order, "the order the pages were collected in, then by id");
    // The balance ends at 0: it was 1 and is 0, told once.
    assert_eq!(got[order.len()..], [format!("balance {t1} 0"), format!("activity 1 0 0 0 0")]);
    assert_eq!((w.model.bal(alice.value, t1), w.owed(alice, t1)), (0, 0));
    step!(w, "one atom more", refused(w.withdraw(alice, t1, 1), "insufficient balance"));
    w.audit_lists("the turn");
    Ok(())
}

/// P3 where only the LAST page in the turn's order can pay: all eight
/// are collected, in order, and the action is done; the seven with
/// nothing to pay are not written. For `place`, a take's leg, `create`
/// and `join`.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn only_the_last_page_covers(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 3);
    let [alice, bob, _carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1, t2] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    // 255 asks: page 7's (31) on the level nearest the pool, the others' two steps on.
    let pages = asks(&mut w, 1, 255, |i| if i >= 224 { 2 } else { 4 });
    assert_eq!(pages[7].len(), 31);
    for round in 0..4 {
        // (Everything owed is collected first: eight actions.)
        for _ in 0..8 {
            w.deposit(alice, t0, 1).unwrap();
        }
        set_balance(&mut w, alice, t1, 0);
        turn_to(&mut w, alice, t0, 0);
        fill(&mut w, bob, 1, px(2), 300_000);
        let owed = w.owed(alice, t1);
        assert_eq!(owed, pages[7].iter().map(|id| w.model.figures(*id).1).sum::<u64>());
        let rows = page_rows(&w, alice);
        let what = format!("round {round}");
        match round {
            // A bid far below the pool, of everything owed.
            0 => {
                step!(w, "a place of one atom too much", refused(w.place(alice, 1, 0, px(-30), owed + 1), "insufficient balance"));
                assert!(w.last.is_empty() && page_rows(&w, alice) == rows);
                let id = step!(w, &what, w.place(alice, 1, 0, px(-30), owed).unwrap());
                // (255 orders: the new one goes into page 7, the only one with room.)
                assert_eq!(w.model.page_of(id), 7);
                step!(w, "the bid is taken back", w.cancel(alice, id).unwrap());
            }
            // A buy from the pool that costs about a third of what is owed.
            1 => {
                step!(w, "a buy of too much", refused(w.take(alice, 1, 0, owed / 90, None, false), "insufficient balance"));
                assert!(w.last.is_empty() && page_rows(&w, alice) == rows);
                step!(w, &what, w.take(alice, 1, 0, owed / 300, None, false).map(|_| ()).unwrap());
            }
            // A market whose quote is all that is owed (the base, of which there is plenty, is tested first).
            2 => {
                step!(w, "a market of one atom too much", refused(w.create(alice, t2, t1, 2_000_000, owed + 1), "insufficient balance"));
                assert!(w.last.is_empty() && page_rows(&w, alice) == rows);
                step!(w, &what, w.create(alice, t2, t1, 2_000_000, owed - 7).map(|_| ()).unwrap());
            }
            // Shares of the pool that cost about half of what is owed.
            _ => {
                let pool = w.model.markets[0].clone();
                let shares = (owed as u128 / 2 * pool.t as u128 / (pool.y + pool.fy) as u128) as u64;
                step!(w, "a join of too much", refused(w.join(alice, 1, shares * 3), "insufficient balance"));
                assert!(w.last.is_empty() && page_rows(&w, alice) == rows);
                step!(w, &what, w.join(alice, 1, shares).unwrap());
            }
        }
        if round == 0 {
            // (The cancel after the place collected page 1.)
            continue;
        }
        assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![0, 1, 2, 3, 4, 5, 6, 7], 0), "{what}");
        let got = brief(&w);
        let want: Vec<String> = pages[7].iter().map(|id| format!("order {id} {} true", w.model.orders[id].taken)).collect();
        assert_eq!(got[..31], want[..], "{what}");
        assert_eq!(got.iter().filter(|e| e.starts_with(&format!("balance {t1} "))).count(), 1, "{what}");
        // Pages 0 to 6 had nothing to pay: their rows are as they were (and are not written).
        let after = page_rows(&w, alice);
        assert_eq!(after[..7], rows[..7], "{what}");
    }
    w.audit_lists("the last page");
    Ok(())
}

/// P4: `place` at 256 orders collects until a page has room, else `too
/// many orders`, the last of its checks; a take's rest at the cap is not
/// placed and the take is done, its collects made (66).
#[psibase::test_case(packages("Tokens", "Trade"))]
fn the_cap_of_256_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 2);
    let [alice, bob, _carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    // Page 6's orders on the nearest level, the others' two steps on.
    let pages = asks(&mut w, 1, 256, |i| if (192..224).contains(&i) { 2 } else { 4 });
    w.audit("256 orders");
    let rows = page_rows(&w, alice);
    // No room, and nothing a collect would remove: refused, as the LAST check.
    turn_to(&mut w, alice, t0, 3);
    step!(w, "the 257th order", refused(w.place(alice, 1, 1, px(6), 100_000), "too many orders"));
    assert!(w.last.is_empty() && page_rows(&w, alice) == rows && w.model.turn[&alice.value] == 3);
    step!(w, "too small, at the cap", refused(w.place(alice, 1, 1, px(6), 9_999), "order too small"));
    step!(w, "no funds, at the cap", refused(w.place(alice, 1, 1, px(6), BIG), "insufficient balance"));
    step!(w, "crossing, at the cap", refused(w.place(alice, 1, 1, px(-3), 100_000), "would cross"));
    // A take whose rest finds no room: it trades, the rest is not placed.
    let r = step!(w, "a take whose rest finds no room", w.take(alice, 1, 0, 2_000_000, Some(px(1)), true).unwrap());
    assert!(r.base > 0 && r.base < 2_000_000 && r.order == 0, "{r:?}");
    // (Every page was collected looking for room: 3 the minimum, then 4, 5, 6, 7, 0, 1, 2.)
    assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![3, 4, 5, 6, 7, 0, 1, 2], 3));
    assert_eq!(w.model.orders.len(), 256);

    // Page 6's level is filled in part: the orders stay, a collect makes no room.
    fill(&mut w, bob, 1, px(2), 1_000_000);
    turn_to(&mut w, alice, t0, 5);
    step!(w, "the 257th order, some paid", refused(w.place(alice, 1, 1, px(6), 100_000), "too many orders"));
    assert!(w.last.is_empty());
    // A take's rest that finds no room after collecting: the take is done, and the
    // page that paid STAYS collected (66): its orders' `taken`, the balance, the turn.
    let owed = w.owed(alice, t1);
    assert!(owed > 0);
    let quote = w.model.bal(alice.value, t1);
    let r = step!(w, "a take whose rest finds no room, a page paying", w.take(alice, 1, 1, 5_000_000, Some(px(1)), true).unwrap());
    assert!(r.base > 0 && r.order == 0, "{r:?}");
    assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![5, 6, 7, 0, 1, 2, 3, 4], 5));
    assert_eq!(w.owed(alice, t1), 0);
    assert_eq!(w.model.bal(alice.value, t1), quote + owed + r.quote, "what the pages owed and what the sale brought");
    let got = brief(&w);
    let want: Vec<String> = pages[6].iter().map(|id| format!("order {id} {} true", w.model.orders[id].taken)).collect();
    assert_eq!(got[..32], want[..]);

    // The level is bought out: page 6's orders are on a closed generation. A place
    // collects from the turn (5: nothing; 6: all 32 removed, the page deleted) and
    // has room: the order goes into page 6, the lowest page with room.
    fill(&mut w, bob, 1, px(2), u64::MAX);
    assert_eq!(w.model.turn[&alice.value], 5);
    let id = step!(w, "a place the collect makes room for", w.place(alice, 1, 1, px(6), 100_000).unwrap());
    assert_eq!((w.model.collected.clone(), w.model.page_of(id), w.model.orders.len()), (vec![5, 6], 6, 225));
    let got = brief(&w);
    assert_eq!(got[..32].iter().map(|e| e.split(' ').nth(1).unwrap().parse::<u64>().unwrap()).collect::<Vec<_>>(), pages[6]);
    assert!(got[..32].iter().all(|e| e.ends_with(" false")));
    assert_eq!(got[32..34], [format!("level 0 true"), format!("order {id} 0 true")][..]);
    // An order the MINIMUM collect removes frees its place too (the cap is tested after
    // it): 31 more orders, 256 again; the far level is bought out, and the turn is at a
    // page of it.
    for _ in 0..31 {
        w.place(alice, 1, 1, px(6), 100_000).unwrap();
    }
    w.events();
    assert_eq!(w.model.orders.len(), 256);
    step!(w, "256 again", refused(w.place(alice, 1, 1, px(8), 100_000), "too many orders"));
    turn_to(&mut w, alice, t0, 2);
    fill(&mut w, bob, 1, px(4), u64::MAX);
    let turn = w.model.turn[&alice.value];
    assert_eq!(turn, 2);
    let id = step!(w, "a place after the minimum collect made room", w.place(alice, 1, 1, px(8), 100_000).unwrap());
    assert_eq!((w.model.collected.clone(), w.model.page_of(id)), (vec![turn], turn));
    w.audit_lists("the cap");
    Ok(())
}

/// P5, M4, Note 3 (67): `cancel` and `claim` look in the sender's own
/// pages; a claim with nothing to pay is done; a claim collects the whole
/// page of its order, once; an order the action's own collect removed is
/// cancelled or claimed all the same; the entry carries what the action
/// paid for the order.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn cancel_and_claim_in_the_senders_pages(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 2);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    // Page 0: 32 asks on the nearest level; page 1: 3 asks two steps on.
    let pages = asks(&mut w, 1, 35, |i| if i < 32 { 2 } else { 4 });
    let theirs = w.place(bob, 1, 1, px(4), 100_000).unwrap();
    w.events();
    // An id that is another account's, or nobody's: `no order` (not owner is withdrawn).
    step!(w, "a cancel of another's order", refused(w.cancel(alice, theirs), "no order"));
    step!(w, "a claim of another's order", refused(w.claim(alice, theirs), "no order"));
    step!(w, "a claim of no order", refused(w.claim(carol, pages[0][0]), "no order"));
    // A claim with nothing to pay: done; its entry, and nothing else.
    let turn = w.model.turn[&alice.value];
    step!(w, "a claim of nothing", w.claim(alice, pages[1][0]).unwrap());
    assert_eq!(brief(&w), [format!("activity 7 1 0 0 {}", pages[1][0])]);
    // (The minimum collect took the turn's page; the claim's own took page 1 if that was another.)
    assert_eq!(w.model.collected, if turn == 1 { vec![1] } else { vec![turn, 1] });
    assert_eq!(w.model.turn[&alice.value], 2, "the claim's own collect moves the turn too");

    // Page 0's level is filled in part. The turn is brought to 1; a claim of ONE order of
    // page 0 collects page 1 (the minimum: nothing) and then the whole of page 0.
    turn_to(&mut w, alice, t0, 1);
    fill(&mut w, bob, 1, px(2), 1_000_000);
    let due: Vec<(u64, u64)> = pages[0].iter().map(|id| (*id, w.model.figures(*id).1)).collect();
    let quote = w.model.bal(alice.value, t1);
    step!(w, "a claim of one order of page 0", w.claim(alice, pages[0][7]).unwrap());
    let mut want: Vec<String> = due.iter().map(|(id, e)| format!("order {id} {e} true")).collect();
    want.push(format!("balance {t1} {}", quote + due.iter().map(|d| d.1).sum::<u64>()));
    // The entry: what the action paid for the order named, not the page's sum.
    want.push(format!("activity 7 1 0 {} {}", due[7].1, pages[0][7]));
    assert_eq!(brief(&w), want);
    assert_eq!((w.model.collected.clone(), w.model.turn[&alice.value]), (vec![1, 0], 1));
    // Now with the turn at page 0: the minimum collect pays the order; the claim does not
    // collect the page a second time, and its entry still carries the payment (67).
    turn_to(&mut w, alice, t0, 0);
    fill(&mut w, bob, 1, px(2), 500_000);
    let e = w.model.figures(pages[0][7]).1;
    assert!(e > 0);
    step!(w, "a claim of an order the minimum collect paid", w.claim(alice, pages[0][7]).unwrap());
    assert_eq!(w.model.collected, [0]);
    assert_eq!(brief(&w).last().unwrap(), &format!("activity 7 1 0 {e} {}", pages[0][7]));
    assert_eq!(brief(&w).iter().filter(|e| e.starts_with("order ")).count(), 32);

    // A cancel of an order the minimum collect PAID and kept: the collect's event, then
    // the cancel's; the entry carries both parts.
    turn_to(&mut w, alice, t0, 0);
    fill(&mut w, bob, 1, px(2), 100_000);
    let id = pages[0][3];
    let (left, e) = w.model.figures(id);
    let taken = w.model.orders[&id].taken;
    assert!(left > 0 && e > 0);
    step!(w, "a cancel of an order the minimum collect paid", w.cancel(alice, id).unwrap());
    let got = brief(&w);
    assert_eq!(got.iter().filter(|g| g.starts_with(&format!("order {id} "))).collect::<Vec<_>>(), [&format!("order {id} {} true", taken + e), &format!("order {id} {} false", taken + e)]);
    assert_eq!(got.last().unwrap(), &format!("activity 6 1 {left} {e} {id}"));
    // The other orders of the page were settled by the collect, not by the cancel.
    assert_eq!(got.iter().filter(|e| e.starts_with("order ")).count(), 33);

    // M4. The level is bought out: page 0's orders are on a closed generation.
    turn_to(&mut w, alice, t0, 0);
    fill(&mut w, bob, 1, px(2), u64::MAX);
    let page: Vec<u64> = ids(&w, alice)[0].clone();
    assert_eq!(page.len(), 31);
    let (id, other) = (page[5], page[9]);
    let (left, e) = w.model.figures(id);
    let taken = w.model.orders[&id].taken;
    // The minimum collect removes all 31; the cancel of one of them is done, with one
    // `orderChanged` for it (the collect's) and its entry carrying what was paid.
    step!(w, "a cancel of an order the minimum collect removed", w.cancel(alice, id).unwrap());
    let got = brief(&w);
    assert_eq!(got.iter().filter(|g| g.starts_with(&format!("order {id} "))).collect::<Vec<_>>(), [&format!("order {id} {} false", taken + e)]);
    assert_eq!(got.last().unwrap(), &format!("activity 6 1 {left} {e} {id}"));
    assert_eq!(got.iter().filter(|e| e.starts_with("order ")).count(), 31);
    assert!(ids(&w, alice)[0].is_empty());
    // It is gone now: `no order`, as is one the same collect removed.
    step!(w, "a cancel of an order that is gone", refused(w.cancel(alice, id), "no order"));
    step!(w, "a claim of an order that is gone", refused(w.claim(alice, other), "no order"));
    // The same for a claim: page 1's level is bought out; its three orders are removed by
    // the minimum collect of the claim that names one of them.
    fill(&mut w, bob, 1, px(4), u64::MAX);
    let page: Vec<u64> = ids(&w, alice)[1].clone();
    let (left, e) = w.model.figures(page[1]);
    step!(w, "a claim of an order the minimum collect removed", w.claim(alice, page[1]).unwrap());
    let got = brief(&w);
    assert_eq!(got[..3].iter().map(|e| e.split(' ').nth(1).unwrap().parse::<u64>().unwrap()).collect::<Vec<_>>(), page);
    assert_eq!(got.last().unwrap(), &format!("activity 7 1 {left} {e} {}", page[1]));
    assert!(w.model.orders.values().all(|o| o.owner != alice.value) && page_rows(&w, alice).is_empty());
    w.audit_lists("cancel and claim");
    Ok(())
}

/// Generations that close while pages are collected in the same action.
/// (a) The 65536 rule: a place by an account that has an order on the
/// nearly empty generation it closes: the minimum collect pays that order
/// (the generation is open then), the join closes it; the next action
/// removes the order and returns what is left of it. (b) A take that
/// buys out a level its own taker has orders on and is short at a later
/// leg: the collect in the middle of the take finds those orders on the
/// generation this very take closed, and what they pay covers the leg.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn generations_closing_while_pages_are_collected(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 2);
    let [alice, bob, _carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    let p = px(2);
    let first = step!(w, "an ask", w.place(alice, 1, 1, p, 1_000_000).unwrap());
    fill(&mut w, bob, 1, p, 999_990);
    // S = 1,000,000 > 10 * 65536. Alice places at the price again.
    let (left, e) = w.model.figures(first);
    assert_eq!(left, 10);
    let second = step!(w, "a place on the nearly empty generation", w.place(alice, 1, 1, p, 50_000).unwrap());
    let got = brief(&w);
    // The collect's event first (paid, kept: the generation was open); then the
    // generation closed, the new one, the new order.
    assert_eq!(got[..4], [format!("order {first} {e} true"), "level 0 false".to_string(), "level 1 true".to_string(), format!("order {second} 0 true")][..]);
    assert_eq!(w.model.orders[&second].g, 1);
    // The next action's minimum collect removes the order of the closed generation
    // and returns its 10 atoms.
    let base = w.model.bal(alice.value, t0);
    step!(w, "the next action", w.withdraw(alice, t1, 1).unwrap());
    assert_eq!(brief(&w)[0], format!("order {first} {e} false"));
    assert_eq!(w.model.bal(alice.value, t0), base + 10);

    // (b) Alice fills page 0 with small bids far away (31 more orders), so that her
    // next asks are in page 1: two asks at a new price a step on; bob's ask a step
    // further. The turn is brought to page 1, so the take's minimum collect takes
    // page 1 while its level is open and untouched (nothing), and page 0 is the next.
    for i in 0..30 {
        w.place(alice, 1, 0, px(-20 - i), 10_000).unwrap();
    }
    // (Page 0: the ask of generation 1 at `p`, and 30 bids; one more to fill it.)
    w.place(alice, 1, 0, px(-60), 10_000).unwrap();
    w.events();
    assert_eq!(ids(&w, alice)[0].len(), 32);
    // Her ask at `p` (page 0) is the level this take will close; bob's is a step on.
    step!(w, "an ask of page 1, far away", w.place(alice, 1, 1, px(9), 100_000).unwrap());
    step!(w, "bob's ask", w.place(bob, 1, 1, px(3), 400_000).unwrap());
    assert_eq!(w.model.page_of(second), 0);
    let amount = 50_000 + 300_000;
    let mut probe = w.model.clone();
    probe.balance.insert((alice.value, t1), BIG);
    probe.turn.insert(alice.value, 1);
    let (base, quote, fee, _) = probe.take(alice.value, 1, 0, amount, Some(px(3)), false).unwrap();
    assert_eq!(base, amount);
    // (In the probe the level at `p` is closed and her order still on it: what it earned.)
    let earned = probe.figures(second).1;
    assert!(earned > 4_000_000 && !probe.is_open(second));
    // Her balance covers the take only with what her own order earns from it.
    w.events();
    let has = w.model.bal(alice.value, t1);
    w.withdraw(alice, t1, has - (quote + fee - earned)).unwrap();
    turn_to(&mut w, alice, t0, 1);
    // One atom more to pay for: short also after every page.
    w.withdraw(alice, t1, 1).unwrap();
    turn_to(&mut w, alice, t0, 1);
    step!(w, "the take, one atom short", refused(w.take(alice, 1, 0, amount, Some(px(3)), false), "insufficient balance"));
    w.deposit(alice, t1, 1).unwrap();
    turn_to(&mut w, alice, t0, 1);
    let r = step!(w, "a take that its own fill pays for", w.take(alice, 1, 0, amount, Some(px(3)), false).unwrap());
    assert_eq!((r.base, r.quote, r.fee), (base, quote, fee));
    // The minimum collect took page 1; the leg that was short took page 0, where her
    // order stood on the generation this take had closed: removed, paid.
    assert_eq!(w.model.collected, [1, 0]);
    let got = brief(&w);
    assert_eq!(got[0], format!("order {second} {earned} false"));
    // Then the take's own events: the two levels, the pool, the trade.
    assert!(got[1..].iter().any(|e| e == "level 1 false") && got.contains(&"traded".to_string()));
    assert_eq!(w.model.bal(alice.value, t1), 0);
    w.audit_lists("the generations");
    Ok(())
}

/// A seeded sequence as `a_sequence`, with an account that has hundreds
/// of orders (it crosses page boundaries, fills pages, empties them and
/// reaches the cap of 256) and two accounts that are short of funds
/// most of the time (so that their actions are covered by what their
/// pages pay, or refused). After EVERY action: the result or refusal,
/// the events (the collects' first and in order), every query of every
/// account with every order's `page`, the page that only applied events,
/// and the holding against the books.
fn a_sequence_of_pages(chain: Chain, seed: u64, steps: usize) {
    let mut w = funded(chain, 3, 4);
    let [alice, bob, carol, dave] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3]];
    let [t0, t1, t2] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    w.create(alice, t0, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.create(bob, t2, t1, 40_000_000_000, 1_300_000_000).unwrap();
    let mut rng = Rng(seed);
    // Alice: 256 orders (the cap) near both pools, both sides. Carol and dave: a few orders
    // each, and little left in their balances.
    let mut i = 0u64;
    while w.model.orders.len() < 256 {
        i += 1;
        let market = 1 + (i % 2) as u32;
        let k = w.model.markets[market as usize - 1].clone();
        let side = rng.below(2) as u8;
        let away = 1 + rng.below(12) as i32;
        let p = near(k.x, k.y, if side == 0 { -away } else { away });
        let v = 10_000 + rng.below(2_000_000);
        let _ = w.place(alice, market, side, p, v);
    }
    for a in [carol, dave] {
        for i in 0..40u64 {
            let market = 1 + (i % 2) as u32;
            let k = w.model.markets[market as usize - 1].clone();
            let side = rng.below(2) as u8;
            let away = 1 + rng.below(6) as i32;
            let _ = w.place(a, market, side, near(k.x, k.y, if side == 0 { -away } else { away }), 10_000 + rng.below(30_000_000));
        }
        for t in [t0, t1, t2] {
            let has = w.model.bal(a.value, t);
            let _ = w.withdraw(a, t, has - has.min(3_000_000));
        }
    }
    w.events();
    w.audit("the orders");
    let mut done = 0;
    let (mut most, mut pages_most, mut collects, mut many, mut refused_cap) = (0, 0, 0, 0, 0);
    for step in 0..steps {
        let what = format!("seed {seed} step {step}: {}", random_action(&mut w, &mut rng));
        if what.contains("Ok(") {
            done += 1;
            collects += w.model.collected.len();
            many += (w.model.collected.len() > 1) as usize;
        } else {
            assert!(w.model.events.is_empty());
            refused_cap += what.contains("too many orders") as usize;
        }
        w.check_events(&what);
        w.audit(&what);
        if step % 10 == 9 {
            w.audit_lists(&what);
        }
        let mine = w.model.orders.values().filter(|o| o.owner == alice.value).count();
        most = most.max(mine);
        pages_most = pages_most.max(w.model.pages[&alice.value].iter().filter(|p| !p.is_empty()).count());
    }
    w.audit_lists("the end of the sequence");
    println!("seed {seed}: {done} of {steps} actions done; pages collected {collects}, actions that collected more than their minimum {many}; the maker had up to {most} orders in {pages_most} pages; `too many orders` {refused_cap} times; {} orders left, dust {:?}", w.model.orders.len(), w.dust);
    assert!(done > steps / 3 && many > 5 && pages_most == 8 && most == 256, "the sequence tests little");
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_of_pages_1(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence_of_pages(chain, 0x6A09E667F3BCC909, 500);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_of_pages_2(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence_of_pages(chain, 0xBB67AE8584CAA73B, 500);
    Ok(())
}

/// Amendment 16. R1: `orders(market: 0)` lists the orders of every
/// market by page then id, which is not by id once a hole was refilled;
/// `orders(market: n)` stays by id; both page by their own cursors. R2:
/// `block` on trades and history. R3: `activity`, every market, newest
/// first, paged. R4: `bestBid`, `bestAsk`, null for an empty side.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn the_queries_of_amendment_16(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = world(chain, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [_t0, t1, t2] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    // No level yet: both sides null.
    let q = "query { public { market(id: 1) { bestBid { m x } bestAsk { m x } } } }";
    assert_eq!(answer(&w.chain, None, q)["public"]["market"], json!({ "bestBid": null, "bestAsk": null }));
    assert_eq!(w.create(carol, t2, t1, X0, Y0), Ok(2));
    // 32 orders in market 2 (page 0), 10 in market 1 (page 1); market 2's are cancelled;
    // 5 new ones in market 1 go to page 0: higher ids in the lower page.
    for _ in 0..32 {
        w.place(alice, 2, 1, px(3), 100_000).unwrap();
    }
    for i in 0..10 {
        w.place(alice, 1, (i % 2) as u8, px(if i % 2 == 0 { -4 - i } else { 4 + i }), 100_000).unwrap();
    }
    w.cancel_all(alice, 2).unwrap();
    for i in 0..5 {
        w.place(alice, 1, 1, px(20 + i), 100_000).unwrap();
    }
    w.place(alice, 2, 0, px(-9), 100_000).unwrap();
    w.events();
    w.audit("the orders");
    let pages = ids(&w, alice);
    assert_eq!((pages[0].len(), pages[1].len()), (6, 10));
    assert!(pages[0][0] > pages[1][9]);
    let best = answer(&w.chain, None, q)["public"]["market"].clone();
    assert_eq!(best, json!({ "bestBid": { "m": px(-4).0, "x": px(-4).1 }, "bestAsk": { "m": px(5).0, "x": px(5).1 } }));
    // Read by pages of 7, following the cursors.
    let read = |market: u32| -> Vec<(u64, u64, u64)> {
        let mut out = Vec::new();
        let mut after = String::new();
        loop {
            let v = answer(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ orders(market: {market}, first: 7{after}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ id page market }} }} }} }}"));
            let list = &v["me"]["orders"];
            out.extend(list["nodes"].as_array().unwrap().iter().map(|n| (n["page"].as_u64().unwrap(), n["id"].as_u64().unwrap(), n["market"].as_u64().unwrap())));
            if list["pageInfo"]["hasNextPage"] != json!(true) {
                return out;
            }
            after = format!(", after: \"{}\"", list["pageInfo"]["endCursor"].as_str().unwrap());
        }
    };
    let every: Vec<(u64, u64, u64)> = pages.iter().enumerate().flat_map(|(p, page)| page.iter().map(move |id| (p as u64, *id))).map(|(p, id)| (p, id, w.model.orders[&id].market as u64)).collect();
    assert_eq!(read(0), every, "every market: by page, then by id");
    let mut of_one: Vec<(u64, u64, u64)> = every.iter().copied().filter(|o| o.2 == 1).collect();
    of_one.sort_by_key(|o| o.1);
    assert_eq!(read(1), of_one, "one market: by id");
    assert_eq!(read(2).len(), 1);
    // A cursor of the one list is none of the other.
    let cursor = |market: u32| answer(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ orders(market: {market}, first: 1) {{ pageInfo {{ endCursor }} }} }} }}"))["me"]["orders"]["pageInfo"]["endCursor"].as_str().unwrap().to_string();
    for (market, from) in [(0, 1), (1, 0)] {
        let reply = ask(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ orders(market: {market}, after: \"{}\") {{ nodes {{ id }} }} }} }}", cursor(from)));
        assert!(reply["errors"][0]["message"].as_str().unwrap().contains("not a cursor"), "{reply}");
    }
    // Trades, for `block`; then `activity`, read by pages of 4.
    w.take(bob, 1, 0, 1_000, None, false).unwrap();
    let block = w.model.block;
    w.take(bob, 2, 1, 1_000, None, false).unwrap();
    w.events();
    w.chain.start_block();
    w.chain.start_block();
    let v = answer(&w.chain, None, "query { public { a: trades(market: 1) { nodes { base block time } } b: trades(market: 2) { nodes { block } } } }");
    assert_eq!(v["public"]["a"]["nodes"], json!([{ "base": 1_000, "block": block, "time": w.model.trade_times[0].1 }]));
    assert_eq!(v["public"]["b"]["nodes"], json!([{ "block": w.model.block }]));
    let mut all = Vec::new();
    let mut after = String::new();
    loop {
        let v = answer(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ activity(first: 4{after}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ market kind order block }} }} }} }}"));
        let list = &v["me"]["activity"];
        all.extend(list["nodes"].as_array().unwrap().iter().cloned());
        if list["pageInfo"]["hasNextPage"] != json!(true) {
            break;
        }
        assert_eq!(list["nodes"].as_array().unwrap().len(), 4);
        after = format!(", after: \"{}\"", list["pageInfo"]["endCursor"].as_str().unwrap());
    }
    // Alice: 3 deposits, 48 places, 32 cancels; newest first, the blocks never rising.
    assert_eq!(all.len(), 3 + 48 + 32);
    assert_eq!((&all[0]["market"], &all[0]["kind"], &all[82]["market"], &all[82]["kind"]), (&json!(2), &json!(5), &json!(0), &json!(0)));
    assert!(all.windows(2).all(|w| w[0]["block"].as_u64() >= w[1]["block"].as_u64()));
    // Somebody else's: refused, as the rest of the personal root.
    let reply = ask(&w.chain, Some(bob), &format!("query {{ me(user: \"{alice}\") {{ activity {{ nodes {{ kind }} }} }} }}"));
    assert!(reply["errors"][0]["message"].as_str().unwrap().contains("permission denied"), "{reply}");
    w.audit_lists("the queries of Amendment 16");
    Ok(())
}

/// An account with more tokens than its row holds balances of (eight):
/// the others are in rows of their own. Every action and every query is
/// what it is for an account with few; `balances` pages by token.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn an_account_with_many_tokens(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 12, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let t = w.tokens.clone();
    w.audit("twelve tokens");
    let read = |w: &World, size: usize| -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        let mut after = String::new();
        loop {
            let v = answer(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ balances(first: {size}{after}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ token amount }} }} }} }}"));
            let list = &v["me"]["balances"];
            out.extend(list["nodes"].as_array().unwrap().iter().map(|n| (n["token"].as_u64().unwrap(), n["amount"].as_u64().unwrap())));
            if list["pageInfo"]["hasNextPage"] != json!(true) {
                return out;
            }
            assert_eq!(list["nodes"].as_array().unwrap().len(), size);
            after = format!(", after: \"{}\"", list["pageInfo"]["endCursor"].as_str().unwrap());
        }
    };
    let want = |w: &World| -> Vec<(u64, u64)> { w.model.balance.iter().filter(|((a, _), v)| *a == alice.value && **v != 0).map(|((_, t), v)| (*t as u64, *v)).collect() };
    for size in [1, 5, 8, 11, 12, 100] {
        assert_eq!(read(&w, size), want(&w), "by {size}");
    }
    // A market of two tokens that are in rows of their own; orders, a fill, a collect.
    step!(w, "a market of the last two tokens", w.create(alice, t[10], t[11], X0, Y0).unwrap());
    let ask = step!(w, "an ask", w.place(alice, 1, 1, px(2), 1_000_000).unwrap());
    step!(w, "a buy by an account with many tokens", w.take(bob, 1, 0, 2_000_000, Some(px(2)), false).unwrap());
    step!(w, "the maker's claim", w.claim(alice, ask).unwrap());
    // Balances of the row brought to nothing (their places are free), one brought back,
    // a token of a row of its own brought to nothing and back.
    for i in [0usize, 3, 7, 9, 11] {
        let has = w.model.bal(alice.value, t[i]);
        step!(w, "a withdrawal of everything", w.withdraw(alice, t[i], has).unwrap());
        assert_eq!(read(&w, 4), want(&w));
    }
    for i in [3usize, 11, 9, 0, 7] {
        step!(w, "a deposit again", w.deposit(alice, t[i], 1_000 + i as u64).unwrap());
        assert_eq!(read(&w, 5), want(&w));
    }
    step!(w, "one atom too much of a token of a row of its own", refused(w.withdraw(alice, t[9], 1_010), "insufficient balance"));
    step!(w, "a market of the first and the tenth", w.create(alice, t[0], t[9], 1_000, 1_009).map(|_| ()).unwrap_err());
    for i in 0..12 {
        let has = w.model.bal(alice.value, t[i]);
        if has > 0 {
            step!(w, "everything out", w.withdraw(alice, t[i], has).unwrap());
        }
    }
    assert!(read(&w, 3).is_empty());
    step!(w, "a deposit into nothing", w.deposit(alice, t[5], 77).unwrap());
    assert_eq!(read(&w, 3), [(t[5] as u64, 77)]);
    w.audit_lists("many tokens");
    Ok(())
}
