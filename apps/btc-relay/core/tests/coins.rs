//! Which coins pay a batch, and who is charged for them (issue 3167): the largest coins pay, the
//! smallest go along, each coin brings what was paid towards spending it. A transaction spends
//! its coins largest first.
use bitcoin::{
    bip32::{Xpriv, Xpub},
    secp256k1::Secp256k1,
    Network, ScriptBuf,
};
use btcbridge_core::*;

/// The test bridge: 2 sat/vB, smallest deposit 1,000, smallest withdrawal 10,000, dust 1,000.
/// One custody input is 105 vB, so a coin costs 210 sat to spend.
fn policy() -> Policy {
    let secp = Secp256k1::new();
    Policy {
        network: "signet".into(),
        xpubs: (1..=3)
            .map(|i| {
                Xpub::from_priv(
                    &secp,
                    &Xpriv::new_master(Network::Signet, &[i; 32]).unwrap(),
                )
                .to_string()
            })
            .collect(),
        fee_rate: 2,
        max_fee_rate: 100,
        service_fee: 100,
        min_withdrawal: 10_000,
        min_deposit: 1000,
        dust: 1000,
        batch_seconds: 300,
        batch_size: 2,
        max_inputs: 64,
        report_blocks: 1000,
    }
}
const COST: u64 = 210;
/// Coin number `n`, found at `height`, with its spending paid for.
fn coin(n: u16, value: u64, height: u32) -> Input {
    Input {
        txid: format!("{n:04x}").repeat(16),
        vout: 0,
        value,
        branch: 0,
        index: n as u32,
        height,
        prepaid: COST,
    }
}
fn p2wpkh() -> String {
    use bitcoin::hashes::Hash;
    hex::encode(ScriptBuf::new_p2wpkh(&bitcoin::WPubkeyHash::from_byte_array([9; 20])).as_bytes())
}
fn pay(id: u64, amount: u64, max_fee: u64) -> Payment {
    Payment {
        id,
        script: p2wpkh(),
        amount,
        max_fee,
    }
}
fn values(plan: &Plan) -> Vec<u64> {
    plan.inputs.iter().map(|i| i.value).collect()
}
/// A small generator of the same numbers every run.
struct Numbers(u64);
impl Numbers {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
    fn shuffled<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        let mut items = items.to_vec();
        for i in (1..items.len()).rev() {
            items.swap(i, self.next(i as u64 + 1) as usize);
        }
        items
    }
}

/// THE FAULT OF ISSUE 3167, in the planner alone: 64 deposits of 1,000 sat and one coin of
/// 2,000,000. Whether the small ones are older or newer, the large coin pays.
#[test]
fn the_largest_coin_pays_whatever_small_coins_there_are_and_whenever_they_came() {
    let p = policy();
    let small_first: Vec<Input> = (0..64)
        .map(|n| coin(n, 1000, 100 + n as u32))
        .chain([coin(64, 2_000_000, 200)])
        .collect();
    let large_first: Vec<Input> = (0..64)
        .map(|n| coin(n, 1000, 300 + n as u32))
        .chain([coin(64, 2_000_000, 200)])
        .collect();
    let request = [pay(1, 500_000, 10_000)];
    for reserve in [&small_first, &large_first] {
        let plan = build_plan(&p, 1, reserve, &request, COST).unwrap();
        // The large coin, and eight of the small ones taken along.
        assert_eq!(values(&plan), [&[2_000_000][..], &[1000; 8][..]].concat());
        assert_eq!(plan.change, 2_008_000 - 500_000 - plan.fee);
        check_plan(&p, &plan).unwrap();
        assert_eq!(
            admit_withdrawal(&p, reserve, &p2wpkh(), 500_000, 10_000, COST).unwrap(),
            Ok(())
        );
    }
    // The same coins, the same plan: when they came is not looked at.
    let ages_differ = |plan: &Plan| {
        plan.inputs
            .iter()
            .map(|i| (i.txid.clone(), i.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ages_differ(&build_plan(&p, 1, &small_first, &request, COST).unwrap()),
        ages_differ(&build_plan(&p, 1, &large_first, &request, COST).unwrap())
    );
}

/// The fewest of the largest coins: the second largest joins only when the largest cannot pay.
#[test]
fn the_fewest_of_the_largest_coins_pay() {
    let p = policy();
    let reserve = [
        coin(1, 50_000, 100),
        coin(2, 300_000, 101),
        coin(3, 20_000, 102),
        coin(4, 100_000, 103),
    ];
    let plan = |amount| build_plan(&p, 1, &reserve, &[pay(1, amount, 10_000)], COST).unwrap();
    // One coin is enough up to its value less the fee (190 vB at 2 sat) and the change kept.
    assert_eq!(values(&plan(298_620)), [300_000]);
    assert_eq!(plan(298_620).change, 1000);
    // One sat more, and the next largest joins (105 vB more).
    assert_eq!(values(&plan(298_621)), [300_000, 100_000]);
    assert_eq!(values(&plan(398_410)), [300_000, 100_000]);
    assert_eq!(values(&plan(398_411)), [300_000, 100_000, 50_000]);
    // All four, and then no more.
    assert_eq!(values(&plan(467_990)), [300_000, 100_000, 50_000, 20_000]);
    assert_eq!(
        build_plan(&p, 1, &reserve, &[pay(1, 467_991, 10_000)], COST).unwrap_err(),
        INSUFFICIENT
    );
    // `max_inputs` holds: with room for two coins the third never joins.
    let two = Policy {
        max_inputs: 2,
        ..p.clone()
    };
    assert_eq!(
        build_plan(&two, 1, &reserve, &[pay(1, 398_411, 10_000)], COST).unwrap_err(),
        INSUFFICIENT
    );
}

/// What goes along: the eight smallest coins worth at least four times what spending one costs
/// (840 sat here; every deposit is) and less than the smallest withdrawal. The ninth stays; so
/// does a coin worth less than that (a small change output) and one that could pay a withdrawal.
#[test]
fn eight_of_the_smallest_go_along_and_the_ninth_stays() {
    assert_eq!(SWEEP_INPUTS, 8);
    let p = policy();
    let mut reserve: Vec<Input> = (0..9).map(|n| coin(n, 1000 + n as u64, 100)).collect();
    reserve.push(coin(20, 839, 100));
    reserve.push(coin(21, 10_000, 100));
    reserve.push(coin(22, 9_999, 100));
    reserve.push(coin(30, 2_000_000, 100));
    let plan = build_plan(&p, 1, &reserve, &[pay(1, 500_000, 10_000)], COST).unwrap();
    assert_eq!(
        values(&plan),
        [2_000_000, 1007, 1006, 1005, 1004, 1003, 1002, 1001, 1000]
    );
    // With the eight gone, the next batch takes the ninth and the 9,999; never the other two.
    let left: Vec<Input> = reserve
        .iter()
        .filter(|i| !plan.inputs.contains(i))
        .cloned()
        .chain([coin(31, 1_500_000, 100)])
        .collect();
    let next = build_plan(&p, 2, &left, &[pay(2, 500_000, 10_000)], COST).unwrap();
    assert_eq!(values(&next), [1_500_000, 9_999, 1008]);
    // A coin of the smallest withdrawal pays as any coin does, largest first.
    let paid_by_all = build_plan(
        &p,
        3,
        &[coin(20, 839, 100), coin(21, 10_000, 100)],
        &[pay(3, 10_000 + 839 - 1000 - 590, 10_000)],
        COST,
    )
    .unwrap();
    assert_eq!(values(&paid_by_all), [10_000, 839]);
    // To the sat: a coin of 840 goes along, one of 839 does not.
    assert_eq!(worth_spending(p.fee_rate), 840);
    let edge = [
        coin(1, 840, 100),
        coin(2, 839, 100),
        coin(3, 2_000_000, 100),
    ];
    assert_eq!(
        values(&build_plan(&p, 4, &edge, &[pay(4, 500_000, 10_000)], COST).unwrap()),
        [2_000_000, 840]
    );
    // A policy with room for one coin takes none along (the place is the payer's); with room
    // for three, two.
    for (max_inputs, swept) in [(1, 0), (3, 2), (9, 8), (64, 8)] {
        let narrow = Policy {
            max_inputs,
            ..p.clone()
        };
        let plan = build_plan(&narrow, 1, &reserve, &[pay(1, 500_000, 10_000)], COST).unwrap();
        assert_eq!(plan.inputs.len(), 1 + swept, "{max_inputs}");
    }
}

/// SMALL COINS PAY ALONE ONLY WHEN THE BRIDGE HAS NO OTHER COIN. With any other, the largest of
/// the others pays and the small ones go along: whoever deposits small coins does not decide
/// what a payment's change is.
///
/// The fault this catches: eight small coins that are worth exactly a payment, its fee and
/// `dust` of change paying it alone while a large coin is free. That payment's fee could not be
/// raised (the coins hold nothing more), whatever its owner allowed.
#[test]
fn small_coins_pay_alone_only_when_there_is_no_other_coin() {
    let p = policy();
    let eight: Vec<Input> = (0..8).map(|n| coin(n, 5000 + n as u64, 100)).collect();
    let small = [5007, 5006, 5005, 5004, 5003, 5002, 5001, 5000];
    let alone = build_plan(&p, 1, &eight, &[pay(1, 10_000, 10_000)], COST).unwrap();
    assert_eq!(values(&alone), small);
    check_plan(&p, &alone).unwrap();
    // One coin more, of any size (another small one, a large one, one not worth taking along):
    // it pays, and the eight go along.
    for other in [5008, 2_000_000, 620] {
        let reserve = [eight.clone(), vec![coin(8, other, 100)]].concat();
        let plan = build_plan(&p, 1, &reserve, &[pay(1, 10_000, 10_000)], COST).unwrap();
        let mut with_it = [&[other][..], &small[..]].concat();
        with_it.sort_by(|a, b| b.cmp(a));
        assert_eq!(values(&plan), with_it);
        check_plan(&p, &plan).unwrap();
    }
    // Twelve small coins: the eight smallest go along, and of the other four as many as needed.
    let twelve: Vec<Input> = (0..12).map(|n| coin(n, 5000 + n as u64, 100)).collect();
    let plan = build_plan(&p, 1, &twelve, &[pay(1, 10_000, 10_000)], COST).unwrap();
    assert_eq!(values(&plan), [&[5011][..], &small[..]].concat());
    let more = build_plan(&p, 1, &twelve, &[pay(1, 45_000, 10_000)], COST).unwrap();
    assert_eq!(values(&more), [&[5011, 5010][..], &small[..]].concat());

    // THE CASE ITSELF: eight small coins worth 12,850, which is a payment of 10,000, the 1,850
    // eight inputs cost and 1,000 of change. Beside a large coin they go along with it, and the
    // payment's fee can be raised as far as its allowance goes (11 sat with eight coins along).
    let exact: Vec<Input> = (0..8)
        .map(|n| coin(n, if n == 0 { 1650 } else { 1600 }, 100))
        .collect();
    let beside = [exact.clone(), vec![coin(8, 2_000_000, 100)]].concat();
    let plan = build_plan(&p, 1, &beside, &[pay(1, 10_000, 10_000)], COST).unwrap();
    assert_eq!((plan.inputs.len(), plan.inputs[0].value), (9, 2_000_000));
    let raised = |fee_rate: u64, plan: &Plan| {
        plan_spending(
            &Policy {
                fee_rate,
                ..p.clone()
            },
            1,
            &plan.inputs,
            &plan.payments,
            COST,
        )
    };
    assert_eq!(raised(11, &plan).unwrap().inputs, plan.inputs);
    // Where the bridge holds nothing else they pay alone, with the least change there is, and
    // no raise is possible: the price of having no other coin.
    let alone = build_plan(&p, 1, &exact, &[pay(1, 10_000, 10_000)], COST).unwrap();
    assert_eq!((alone.inputs.len(), alone.change), (8, 1000));
    assert_eq!(raised(3, &alone).unwrap_err(), INSUFFICIENT);
}

/// IF THE BRIDGE SAYS IT CANNOT PAY, NO `max_inputs` OF ITS COINS CAN. The coins that go along
/// are the smallest small ones; when the payers leave them few places, the largest coins of all
/// may pay more than payers and the smallest together. Those are tried last.
///
/// The faults this catches: a payment the bridge's largest coins can pay refused, or made to
/// wait, because places went to its smallest coins; the most that can be asked said lower than
/// what the planner pays.
#[test]
fn the_largest_coins_of_all_are_the_last_resort() {
    // Two places, and four small coins: the two smallest cannot pay 10,000, the two largest can.
    let two = Policy {
        max_inputs: 2,
        ..policy()
    };
    let four = [
        coin(1, 9999, 100),
        coin(2, 9999, 100),
        coin(3, 1000, 100),
        coin(4, 1000, 100),
    ];
    let plan = build_plan(&two, 1, &four, &[pay(1, 10_000, 10_000)], COST).unwrap();
    assert_eq!(values(&plan), [9999, 9999]);
    check_plan(&two, &plan).unwrap();
    assert_eq!(
        admit_withdrawal(&two, &four, &p2wpkh(), 10_000, 10_000, COST).unwrap(),
        Ok(())
    );

    // 64 places: 60 coins of 20,000, four of 9,999 and four of 1,000 (all eight are small). The
    // 60 with the four smallest pay 1,189,390 at most; the 64 largest pay 1,225,386, and that is
    // the most that can be asked.
    let p = policy();
    let reserve: Vec<Input> = (0..60)
        .map(|n| coin(n, 20_000, 100))
        .chain((60..64).map(|n| coin(n, 9999, 100)))
        .chain((64..68).map(|n| coin(n, 1000, 100)))
        .collect();
    let most = 60 * 20_000 + 4 * 9999 - 13_610 - 1000;
    assert_eq!(most, 1_225_386);
    assert_eq!(
        admit_withdrawal(&p, &reserve, &p2wpkh(), most + 1, 10_000, COST).unwrap(),
        Err(Refusal::Amount { most, fee: 380 })
    );
    let plan = build_plan(&p, 1, &reserve, &[pay(1, most, 10_000)], COST).unwrap();
    assert_eq!(
        (plan.inputs.len(), plan.change, plan.inputs[63].value),
        (64, 1000, 9999)
    );
    // (An amount the payers and the smallest can pay is still paid by them: the last resort
    // is the last.)
    let plan = build_plan(&p, 1, &reserve, &[pay(1, 1_189_390, 10_000)], COST).unwrap();
    assert_eq!(
        (plan.inputs.len(), plan.change, plan.inputs[63].value),
        (64, 1000, 1000)
    );
}

/// WHO IS CHARGED. A payment is charged what a one-coin payment costs, however many coins the
/// bridge takes along: each coin brings what was paid towards spending it, and the batch pays for
/// its change.
#[test]
fn a_payment_is_charged_the_same_with_and_without_swept_coins() {
    let p = policy();
    let large = coin(30, 2_000_000, 100);
    let alone = build_plan(&p, 1, &[large.clone()], &[pay(1, 500_000, 380)], COST).unwrap();
    // 190 vB at 2 sat: the transaction's fee, and what the payment is charged (the coin brings
    // 210, the change takes 210).
    assert_eq!(
        (alone.fee, alone.fees.clone(), alone.charged()),
        (380, vec![380], 380)
    );
    assert_eq!(alone.change_prepaid, COST);
    let with_small: Vec<Input> = (0..8)
        .map(|n| coin(n, 1000, 100))
        .chain([large.clone()])
        .collect();
    let swept = build_plan(&p, 1, &with_small, &[pay(1, 500_000, 380)], COST).unwrap();
    assert_eq!(swept.inputs.len(), 9);
    // 85 + 9 * 105 vB at 2 sat for the miners; the payment is charged 380 as before.
    assert_eq!((swept.fee, swept.fees.clone()), (2060, vec![380]));
    assert_eq!(swept.change, 2_008_000 - 500_000 - 2060);
    // One sat less of allowance is refused in both.
    for reserve in [&[large.clone()][..], &with_small[..]] {
        assert_eq!(
            build_plan(&p, 1, reserve, &[pay(1, 500_000, 379)], COST).unwrap_err(),
            "Withdrawal network fee cap exceeded"
        );
        assert_eq!(
            admit_withdrawal(&p, reserve, &p2wpkh(), 500_000, 379, COST).unwrap(),
            Err(Refusal::Allowance { least: 380 })
        );
    }
    // Two payments share the charge. (One more output: 31 vB.)
    let two = build_plan(
        &p,
        1,
        &with_small,
        &[pay(1, 500_000, 1000), pay(2, 20_000, 1000)],
        COST,
    )
    .unwrap();
    assert_eq!((two.fee, two.fees.clone()), (2122, vec![221, 221]));
    // Four share 566, which four does not divide: the odd satoshis are the first payments',
    // and nothing of the charge is left for the bridge to pay.
    let four = build_plan(
        &Policy {
            batch_size: 4,
            ..p.clone()
        },
        1,
        &with_small,
        &[
            pay(1, 500_000, 1000),
            pay(2, 20_000, 1000),
            pay(3, 20_000, 1000),
            pay(4, 20_000, 1000),
        ],
        COST,
    )
    .unwrap();
    assert_eq!(
        (four.fee, four.fees.clone()),
        (2246, vec![142, 142, 141, 141])
    );
    assert_eq!(four.fees.iter().sum::<u64>(), four.fee - 9 * COST + COST);
    // A coin that brings nothing (and a change that takes nothing) is charged in full: the
    // arithmetic before issue 3167.
    let unpaid = Input {
        prepaid: 0,
        ..large.clone()
    };
    let old = build_plan(&p, 1, &[unpaid], &[pay(1, 500_000, 380)], 0).unwrap();
    assert_eq!((old.fee, old.fees), (380, vec![380]));
    // What the change takes is the plan's own figure.
    let dear_change = build_plan(&p, 1, &[large], &[pay(1, 500_000, 1000)], 500).unwrap();
    assert_eq!((dear_change.fee, dear_change.fees), (380, vec![670]));
    assert_eq!(dear_change.change_prepaid, 500);
}

/// Coins never bring more than the batch's fee and what its change takes; a set that does is a
/// defect in the stored data, said, and never a negative charge.
#[test]
fn coins_that_bring_more_than_the_fee_are_refused() {
    let p = policy();
    let rich = Input {
        prepaid: 591,
        ..coin(1, 2_000_000, 100)
    };
    assert_eq!(
        build_plan(&p, 1, &[rich.clone()], &[pay(1, 500_000, 10_000)], COST).unwrap_err(),
        "The coins' prepaid cost exceeds the batch's fee"
    );
    let exact = Input {
        prepaid: 590,
        ..rich
    };
    let plan = build_plan(&p, 1, &[exact], &[pay(1, 500_000, 10_000)], COST).unwrap();
    assert_eq!(plan.fees, vec![0]);
}

/// A RAISED FEE (the service's `bump`: the same coins and payments at a higher rate). Every coin
/// is kept, each still brings what was paid for it at deposit, and the whole increase is charged
/// to the payments, inside their allowances or not at all.
#[test]
fn a_raised_fee_keeps_every_coin_and_is_charged_to_the_payments() {
    let p = policy();
    let reserve: Vec<Input> = (0..20)
        .map(|n| coin(n, 1000, 100))
        .chain([coin(30, 2_000_000, 100)])
        .collect();
    let first = build_plan(&p, 1, &reserve, &[pay(1, 500_000, 10_000)], COST).unwrap();
    assert_eq!(
        (first.inputs.len(), first.fee, first.fees.clone()),
        (9, 2060, vec![380])
    );
    let at = |fee_rate| {
        plan_spending(
            &Policy {
                fee_rate,
                ..p.clone()
            },
            1,
            &first.inputs,
            &first.payments,
            first.change_prepaid,
        )
    };
    // 1,030 vB at 11 sat, less the 9 * 210 the coins brought, plus 210 for the change.
    let raised = at(11).unwrap();
    assert_eq!(raised.inputs, first.inputs);
    assert_eq!((raised.fee, raised.fees.clone()), (11_330, vec![9650]));
    assert_eq!(raised.change, first.change - (11_330 - 2060));
    // At 12 sat the charge passes the allowance of 10,000: refused, and the bridge pays nothing.
    assert_eq!(at(12).unwrap_err(), "Withdrawal network fee cap exceeded");
    // The same payment from the large coin alone could be raised to 52 sat (190 vB).
    let alone = build_plan(
        &p,
        1,
        &[coin(30, 2_000_000, 100)],
        &[pay(1, 500_000, 10_000)],
        COST,
    )
    .unwrap();
    let alone_at = |fee_rate| {
        plan_spending(
            &Policy {
                fee_rate,
                ..p.clone()
            },
            1,
            &alone.inputs,
            &alone.payments,
            alone.change_prepaid,
        )
    };
    assert_eq!(alone_at(52).unwrap().fees, vec![9880]);
    assert_eq!(
        alone_at(53).unwrap_err(),
        "Withdrawal network fee cap exceeded"
    );
    // A rate at which the swept coins cost more than they are worth and the change cannot make
    // it up is refused as unpayable, never planned with fewer coins.
    let tight = [coin(1, 1000, 100), coin(30, 12_800, 100)];
    let small_change = build_plan(&p, 1, &tight, &[pay(1, 11_000, 100_000)], COST).unwrap();
    assert_eq!((small_change.inputs.len(), small_change.change), (2, 2210));
    let dear = plan_spending(
        &Policy {
            fee_rate: 10,
            ..p.clone()
        },
        1,
        &small_change.inputs,
        &small_change.payments,
        small_change.change_prepaid,
    );
    assert_eq!(dear.unwrap_err(), INSUFFICIENT);
    // A raised rate is not held to the smallest-deposit bound, which is about the rate deposits
    // were taken at: at 11 sat a coin costs 1,155 to spend and the smallest deposit is 1,000.
    assert!(Policy {
        fee_rate: 11,
        ..p.clone()
    }
    .validate()
    .is_err());
}

/// `plan_spending` chooses nothing: it spends every coin it is given, in the one order, even a
/// coin the payment does not need; and a stored plan is checked against exactly that.
#[test]
fn a_plan_made_earlier_is_rebuilt_from_its_own_coins_and_none_is_chosen_again() {
    let p = policy();
    let coins = [coin(2, 300_000, 100), coin(1, 2_000_000, 100)];
    let request = [pay(1, 500_000, 10_000)];
    // Chosen: the large coin alone.
    assert_eq!(
        values(&build_plan(&p, 1, &coins, &request, COST).unwrap()),
        [2_000_000]
    );
    // Given both: both, largest first, whatever order they are given in.
    let both = plan_spending(&p, 1, &coins, &request, COST).unwrap();
    assert_eq!(values(&both), [2_000_000, 300_000]);
    assert_eq!((both.fee, both.fees.clone()), (590, vec![380]));
    let turned = [coins[1].clone(), coins[0].clone()];
    assert_eq!(plan_spending(&p, 1, &turned, &request, COST).unwrap(), both);
    check_plan(&p, &both).unwrap();
    // A stored plan that is not that transaction is refused: another order of its coins, another
    // fee, another charge.
    let mut reordered = both.clone();
    reordered.inputs.reverse();
    let mut cheaper = both.clone();
    cheaper.fee -= 1;
    let mut charged_less = both.clone();
    charged_less.fees[0] -= 1;
    for wrong in [reordered, cheaper, charged_less] {
        assert_eq!(
            check_plan(&p, &wrong).unwrap_err(),
            "Transaction differs from deterministic batch"
        );
    }
    // No coins, more coins than a batch may spend, the same coin twice: refused.
    assert_eq!(
        plan_spending(&p, 1, &[], &request, COST).unwrap_err(),
        "Batch size limit"
    );
    let one = Policy {
        max_inputs: 1,
        ..p.clone()
    };
    assert_eq!(
        plan_spending(&one, 1, &coins, &request, COST).unwrap_err(),
        "Batch size limit"
    );
    assert_eq!(
        plan_spending(&p, 1, &[coins[0].clone(), coins[0].clone()], &request, COST).unwrap_err(),
        "Invalid/duplicate custody input"
    );
    // Coins that do not cover the payment: unpayable.
    assert_eq!(
        plan_spending(&p, 1, &coins[..1], &request, COST).unwrap_err(),
        INSUFFICIENT
    );
}

/// SMALL COINS NEVER LOWER HOW MANY LARGE COINS A BATCH SPENDS. A batch has 64 places. While the
/// payers leave 8 free, 8 small coins go along; a payment that needs more payers has them, and
/// the small coins give up their places one by one.
#[test]
fn small_coins_give_up_their_places_to_the_payers_a_payment_needs() {
    let p = policy();
    let reserve: Vec<Input> = (0..8)
        .map(|n| coin(n, 1000, 100))
        .chain((8..72).map(|n| coin(n, 20_000, 100)))
        .collect();
    let plan = |amount| build_plan(&p, 1, &reserve, &[pay(1, amount, 10_000)], COST).unwrap();
    let small = |plan: &Plan| plan.inputs.iter().filter(|i| i.value == 1000).count();
    // 64 coins cost 85 + 64 * 105 vB at 2 sat, and 1,000 of change is kept.
    let kept = 13_610 + 1000;
    // 56 payers and the 8 small coins.
    let with_all = 56 * 20_000 + 8 * 1000 - kept;
    assert_eq!(
        (plan(with_all).inputs.len(), small(&plan(with_all))),
        (64, 8)
    );
    // One sat more: 57 payers, and 7 small coins.
    assert_eq!(
        (plan(with_all + 1).inputs.len(), small(&plan(with_all + 1))),
        (64, 7)
    );
    // All 64 large coins, and no small one.
    let most = 64 * 20_000 - kept;
    assert_eq!((plan(most).inputs.len(), small(&plan(most))), (64, 0));
    assert_eq!(plan(most).fees, vec![380]);
    assert_eq!(
        build_plan(&p, 1, &reserve, &[pay(1, most + 1, 10_000)], COST).unwrap_err(),
        INSUFFICIENT
    );
    // And admission says the same figure, to the sat.
    assert_eq!(
        admit_withdrawal(&p, &reserve, &p2wpkh(), most + 1, 10_000, COST).unwrap(),
        Err(Refusal::Amount { most, fee: 380 })
    );
}

/// A plan is a function of the SET of coins offered, whatever order they are given in; it is the
/// transaction `plan_spending` makes of its own coins, in any order; and at the policy's rate its
/// payments are charged what one coin costs, whatever was taken. Held over many sets, with small
/// coins, equal values and changes of policy limits among them.
#[test]
fn a_plan_is_a_function_of_the_coins_offered_and_is_rebuilt_from_its_own() {
    let mut numbers = Numbers(0x3167_2026_1222);
    let (mut planned, mut unpayable, mut with_sweeps, mut several_payers) = (0, 0, 0, 0);
    for round in 0..400 {
        let p = Policy {
            max_inputs: [1, 2, 5, 9, 64][numbers.next(5) as usize],
            min_withdrawal: [1000, 10_000, 50_000][numbers.next(3) as usize],
            ..policy()
        };
        let count = 1 + numbers.next(40) as u16;
        let reserve: Vec<Input> = (0..count)
            .map(|n| {
                let value = match numbers.next(4) {
                    0 => 1000,
                    1 => 1000 + numbers.next(9000),
                    2 => 10_000 + numbers.next(90_000),
                    _ => 100_000 + numbers.next(900_000),
                };
                coin(n, value, 100 + numbers.next(50) as u32)
            })
            .collect();
        let requests: Vec<Payment> = (0..1 + numbers.next(2))
            .map(|n| pay(n + 1, p.min_withdrawal + numbers.next(600_000), 100_000))
            .collect();
        let plan = match build_plan(&p, round, &reserve, &requests, COST) {
            Ok(plan) => plan,
            Err(e) => {
                assert_eq!(e, INSUFFICIENT, "{round}");
                unpayable += 1;
                continue;
            }
        };
        planned += 1;
        let sweeps = plan
            .inputs
            .iter()
            .filter(|i| i.value < p.min_withdrawal)
            .count();
        with_sweeps += usize::from(sweeps > 0);
        several_payers += usize::from(plan.inputs.len() - sweeps > 1);
        assert!(plan.inputs.len() <= p.max_inputs as usize, "{round}");
        // The same set in another order: the same plan.
        assert_eq!(
            build_plan(&p, round, &numbers.shuffled(&reserve), &requests, COST).unwrap(),
            plan,
            "{round}"
        );
        // Its own coins again, in another order: the same plan.
        assert_eq!(
            plan_spending(
                &p,
                round,
                &numbers.shuffled(&plan.inputs),
                &plan.payments,
                plan.change_prepaid
            )
            .unwrap(),
            plan,
            "{round}"
        );
        // Largest first.
        assert!(
            plan.inputs.windows(2).all(|w| w[0].value >= w[1].value),
            "{round}"
        );
        check_plan(&p, &plan).unwrap();
        // The charge at the policy's rate is that of one coin, whatever was taken.
        let outputs: u64 = plan.payments.len() as u64 * 31;
        assert_eq!(plan.charged(), (85 - 31 + outputs + 105) * 2, "{round}");
    }
    // (The rounds are worth something: all four kinds happened often.)
    assert!(planned > 100 && unpayable > 10, "{planned} {unpayable}");
    assert!(
        with_sweeps > 50 && several_payers > 20,
        "{with_sweeps} {several_payers}"
    );
}

/// Admission says the most the coins a batch may take can pay, and the planner agrees to the sat.
#[test]
fn the_most_that_can_be_asked_is_what_the_planner_pays() {
    let p = policy();
    // 8 small coins, 60 of 20,000 and one of 2,000,000: the most a batch's 64 places can pay is
    // the 61 others and the 3 smallest.
    let reserve: Vec<Input> = (0..8)
        .map(|n| coin(n, 1000, 100))
        .chain((8..68).map(|n| coin(n, 20_000, 100)))
        .chain([coin(68, 2_000_000, 100)])
        .collect();
    let value = 3 * 1000 + 60 * 20_000 + 2_000_000;
    // 85 + 64 * 105 vB at 2 sat, and 1,000 of change kept.
    let most = value - 13_610 - 1000;
    let refused = admit_withdrawal(&p, &reserve, &p2wpkh(), most + 1, 10_000, COST).unwrap();
    assert_eq!(refused, Err(Refusal::Amount { most, fee: 380 }));
    assert_eq!(
        admit_withdrawal(&p, &reserve, &p2wpkh(), most, 10_000, COST).unwrap(),
        Ok(())
    );
    let plan = build_plan(&p, 1, &reserve, &[pay(1, most, 10_000)], COST).unwrap();
    assert_eq!(
        (plan.inputs.len(), plan.change, plan.fees.clone()),
        (64, 1000, vec![380])
    );
    // Nothing a batch may take can pay the smallest withdrawal: said as nothing.
    let poor = [coin(1, 5000, 100), coin(2, 5500, 100)];
    assert_eq!(
        admit_withdrawal(&p, &poor, &p2wpkh(), 10_000, 10_000, COST).unwrap(),
        Err(Refusal::Amount { most: 0, fee: 0 })
    );
}

/// A PAYMENT IS CHARGED NO MORE IN COMPANY THAN ALONE, whatever it pays to and whatever coins
/// pay it, as long as every coin brought the cost of spending it. A request is admitted on what
/// it is charged alone (`admit_withdrawal`), so in every batch it is inside its allowance and
/// `choose_batch` sets none aside for it: which is why a bridge whose coins were all paid for at
/// its one fee rate has no request "set aside for its fee allowance".
///
/// The faults this catches: a share of the fee that counts the inputs again (a batch of several
/// coins charged more than a batch of one); a charge that depends on which coins pay.
#[test]
fn a_payment_admitted_alone_is_inside_its_allowance_in_every_batch() {
    let p = Policy {
        batch_size: 8,
        ..policy()
    };
    // Every kind of output the bridge pays to: p2pkh, p2sh, p2wpkh, p2wsh, p2tr.
    let scripts = [
        format!("76a914{}88ac", "09".repeat(20)),
        format!("a914{}87", "09".repeat(20)),
        format!("0014{}", "09".repeat(20)),
        format!("0020{}", "09".repeat(32)),
        format!("5120{}", "09".repeat(32)),
    ];
    let to = |id: u64, kind: usize, max_fee: u64| Payment {
        id,
        script: scripts[kind].clone(),
        amount: 20_000,
        max_fee,
    };
    let large = coin(0, 5_000_000, 100);
    let alone: Vec<u64> = (0..5)
        .map(|kind| {
            quote_plan(&p, 1, &[large.clone()], &[to(1, kind, u64::MAX)], COST)
                .unwrap()
                .charged()
        })
        .collect();
    assert_eq!(alone, [386, 382, 380, 404, 404]);

    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    for round in 0..300 {
        // Coins of every size, in any number: large ones that pay, small ones that go along,
        // middling ones a payment may need several of.
        let mut coins = vec![large.clone()];
        for n in 1..=numbers.next(40) as u16 {
            let value = match numbers.next(3) {
                0 => 1000 + numbers.next(9000),
                1 => 10_000 + numbers.next(30_000),
                _ => 100_000 + numbers.next(900_000),
            };
            coins.push(coin(n, value, 100 + n as u32));
        }
        // The large coin is not always offered: then several coins pay.
        if numbers.next(2) == 0 {
            coins.remove(0);
        }
        let payments: Vec<Payment> = (1..=2 + numbers.next(7))
            .map(|id| {
                let kind = numbers.next(5) as usize;
                // An allowance of exactly what the request is charged alone.
                to(id, kind, alone[kind])
            })
            .collect();
        let choice = choose_batch(&p, 1, &coins, &payments, COST).unwrap();
        assert_eq!(choice.over_fee_cap, [] as [u64; 0], "round {round}");
        if let Some(plan) = &choice.plan {
            for (payment, fee) in plan.payments.iter().zip(&plan.fees) {
                assert!(*fee <= payment.max_fee, "round {round}: {plan:?}");
            }
            // Whatever coins pay, the payments together are charged for the outputs and for
            // one input: the coins' number is not in it.
            let alone_with_these: u64 = quote_plan(&p, 1, &coins, &plan.payments[..1], COST)
                .unwrap()
                .charged();
            assert_eq!(
                alone_with_these,
                alone[scripts
                    .iter()
                    .position(|s| *s == plan.payments[0].script)
                    .unwrap()],
                "round {round}"
            );
        }
    }

    // (And the state is not unreachable by construction: coins that brought nothing charge a
    // payment for every one of them, and one with the same allowance is set aside.)
    let unpaid: Vec<Input> = (1..=4)
        .map(|n| Input {
            prepaid: 0,
            ..coin(n, 30_000, 100)
        })
        .collect();
    let choice = choose_batch(&p, 1, &unpaid, &[to(1, 2, alone[2])], COST).unwrap();
    assert_eq!((choice.plan, choice.over_fee_cap), (None, vec![1]));
}
