//! The queries' decisions, natively: who reads a ticket, what a stored
//! transfer is, the merged history, and the walk over the token
//! service's list of what the escrow holds.

use crate::logic::*;
use crate::{came_through_another_app, page_size, step_name};
use escrow_core::envelope::{self, Envelope};
use escrow_core::{step, KIND_HELD, KIND_RELEASED};
use psibase::{account, AccountNumber};

const ESCROW: u64 = account!("escrow").value;
const ALICE: u64 = account!("alice").value;
const BOB: u64 = account!("bob").value;
const CAROL: u64 = account!("carol").value;
const DAVE: u64 = account!("dave").value;
/// A ticket's number, and one of the upper half of the 64 bits: what a
/// stored event has of it is a negative number.
const ID: u64 = 0x8000_0000_0000_0007;

fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

fn deal() -> Parties {
    Parties {
        buyer: ALICE,
        seller: BOB,
        agent: CAROL,
    }
}

fn packed(
    step: u8,
    by: u64,
    held: u64,
    buyer: u64,
    agent: u64,
    flags: (bool, bool),
    data: &[u8],
) -> String {
    hex(&envelope::pack(&Envelope {
        step,
        closed: flags.0,
        disputed: flags.1,
        by,
        held,
        buyer,
        agent,
        expires: 5000,
        data: data.to_vec(),
    }))
}

/// One transfer as the token service's `transfersIn` answers it: `seq`
/// is its number, its place in history. (`data`: hex digits.)
#[allow(clippy::too_many_arguments)]
fn transfer(
    seq: u64,
    from: (u64, u64, u8),
    to: (u64, u64, u8),
    amount: u64,
    memo: &str,
    data: &str,
    by: u64,
) -> r_tokens::TransferRecord {
    use psibase::services::tokens::{Address, Kind, Seq, Tag, TransferFlags};
    let address = |(trustee, beneficiary, kind): (u64, u64, u8)| Address {
        trustee: AccountNumber::new(trustee),
        beneficiary: AccountNumber::new(beneficiary),
        kind: Kind(kind),
        tag: Tag(if kind == 0 { 0 } else { ID }),
    };
    r_tokens::TransferRecord {
        seq: Seq(seq),
        token_id: 7,
        from: address(from),
        to: address(to),
        amount,
        flags: TransferFlags(0),
        by: AccountNumber::new(by),
        memo: memo.to_string(),
        data: unhex(data).expect("hex digits"),
    }
}

/// One row of the escrow's stored `stepped` events. `seq` is the step's
/// place in history (the number the escrow took for it); the row's
/// number in the stored history runs THE OTHER WAY here, so that a merge
/// by it would put the steps in the wrong places.
fn said(
    seq: u64,
    parties: &Parties,
    by: u64,
    step: u8,
    disputed: bool,
    closed: bool,
    memo: &str,
) -> serde_json::Value {
    serde_json::json!({
        "ROWID": (100_000 - seq).to_string(), "seq": stored(seq), "ticket": stored(ID), "token_id": 7, "buyer": name(parties.buyer), "seller": name(parties.seller),
        "agent": name(parties.agent), "by": name(by), "step": step, "expires": 5000, "disputed": disputed, "proposer": "",
        "prop_seller": "0", "prop_buyer": "0", "closed": closed, "memo": memo, "data": "0a0b",
    })
}

fn funding(buyer: u64) -> (u64, u64, u8) {
    (buyer, ESCROW, 16)
}
fn held(seller: u64) -> (u64, u64, u8) {
    (ESCROW, seller, KIND_HELD)
}
fn released(party: u64) -> (u64, u64, u8) {
    (ESCROW, party, KIND_RELEASED)
}
fn own(party: u64) -> (u64, u64, u8) {
    (party, party, 0)
}

fn read(transfers: &[r_tokens::TransferRecord], stepped: &[serde_json::Value]) -> Vec<Deal> {
    let transfers: Vec<Transfer> = transfers.iter().map(Transfer::of).collect();
    let stepped =
        stepped_from_json(&serde_json::Value::Array(stepped.to_vec()).to_string()).unwrap();
    deals(ESCROW, merge(ESCROW, transfers, stepped))
}

/// A deal: opened (row 10), a release with a memo (12), then, where
/// `disputed`, a dispute (14) and the agent's split (16, 17).
fn a_deal(disputed: bool) -> (Vec<r_tokens::TransferRecord>, Vec<serde_json::Value>) {
    let mut transfers = vec![
        transfer(
            10,
            funding(ALICE),
            held(BOB),
            1000,
            "a bicycle",
            &packed(step::OPEN, ALICE, 1000, ALICE, CAROL, (false, false), &[]),
            ESCROW,
        ),
        transfer(
            12,
            held(BOB),
            released(BOB),
            300,
            "first half",
            &packed(
                step::RELEASE,
                ALICE,
                700,
                ALICE,
                CAROL,
                (false, false),
                &[1, 2, 3],
            ),
            ESCROW,
        ),
    ];
    let mut stepped = vec![];
    if disputed {
        stepped.push(said(
            14,
            &deal(),
            BOB,
            step::DISPUTE,
            true,
            false,
            "where is the rest",
        ));
        transfers.push(transfer(
            16,
            held(BOB),
            released(BOB),
            200,
            "split",
            &packed(step::RESOLVE, CAROL, 500, ALICE, CAROL, (false, true), &[]),
            ESCROW,
        ));
        transfers.push(transfer(
            17,
            held(BOB),
            released(ALICE),
            500,
            "split",
            &packed(step::RESOLVE, CAROL, 0, ALICE, CAROL, (false, true), &[]),
            ESCROW,
        ));
    }
    (transfers, stepped)
}

#[test]
fn the_parties_read_all_the_agent_only_once_disputed_and_nobody_else_anything() {
    let p = deal();
    for disputed in [false, true] {
        assert_eq!(access(Some(ALICE), &p, disputed), Access::Full);
        assert_eq!(access(Some(BOB), &p, disputed), Access::Full);
        assert_eq!(access(Some(DAVE), &p, disputed), Access::None, "a stranger");
        assert_eq!(access(Some(ESCROW), &p, disputed), Access::None);
        assert_eq!(access(None, &p, disputed), Access::None, "nobody signed in");
        assert_eq!(access(Some(0), &p, disputed), Access::None);
    }
    assert_eq!(
        access(Some(CAROL), &p, false),
        Access::Brief,
        "the agent before a dispute"
    );
    assert_eq!(
        access(Some(CAROL), &p, true),
        Access::Full,
        "the agent after"
    );
    // No account 0 reads a ticket whose proposer or anything else is 0.
    assert_eq!(
        access(
            Some(0),
            &Parties {
                buyer: 0,
                seller: 0,
                agent: 0
            },
            true
        ),
        Access::None
    );
    assert_eq!(roles(ALICE, &p), ["buyer"]);
    assert_eq!(roles(BOB, &p), ["seller"]);
    assert_eq!(roles(CAROL, &p), ["agent"]);
    assert!(roles(DAVE, &p).is_empty());
}

/// A TRANSFER OF THE TOKEN SERVICE'S LOG IS KEPT WHOLE: its number (its
/// place in history), both full addresses with their kinds and tags, the
/// amount, the memo, the data and whose act it was.
#[test]
fn a_transfer_of_the_log_keeps_its_number_both_addresses_and_its_data() {
    let record = transfer(
        0x8000_0000_0000_000a,
        funding(ALICE),
        held(BOB),
        1000,
        "a bicycle",
        "0a0b",
        ESCROW,
    );
    let t = Transfer::of(&record);
    assert_eq!(
        (t.rowid, t.token, t.amount, t.memo.as_str(), t.by),
        (0x8000_0000_0000_000a, 7, 1000, "a bicycle", ESCROW)
    );
    assert_eq!(
        (t.from.trustee, t.from.beneficiary, t.from.kind, t.from.tag),
        (ALICE, ESCROW, 16, ID)
    );
    assert_eq!(
        (t.to.trustee, t.to.beneficiary, t.to.kind, t.to.tag),
        (ESCROW, BOB, KIND_HELD, ID)
    );
    assert_eq!(t.data, [10, 11]);
    // An own balance has no tag.
    let none = Transfer::of(&transfer(12, own(ALICE), own(BOB), 1, "", "", ALICE));
    assert_eq!((none.from.tag, none.to.tag), (0, 0));
    // A STEP'S NUMBER IN A STORED EVENT IS ITS BITS AS A SIGNED NUMBER: a
    // number, or its digits; never hex text.
    assert!(stored(ID) < 0);
    let mut step = said(ID, &deal(), BOB, step::DISPUTE, true, false, "");
    let seq_of = |row: &serde_json::Value| {
        stepped_from_json(&serde_json::Value::Array(vec![row.clone()]).to_string())
            .map(|rows| rows[0].seq)
    };
    assert_eq!(seq_of(&step), Ok(ID));
    step["seq"] = stored(ID).to_string().into();
    assert_eq!(seq_of(&step), Ok(ID));
    step["seq"] = 7.into();
    assert_eq!(seq_of(&step), Ok(7));
    for bad in [
        serde_json::json!("0x7"),
        serde_json::json!("abc"),
        serde_json::Value::Null,
    ] {
        step["seq"] = bad;
        assert!(seq_of(&step).is_err(), "a number, never hex text");
    }
    assert_eq!(unhex("0A0b"), Some(vec![10, 11]));
    assert_eq!(unhex("0"), None);
    assert_eq!(unhex("zz"), None);
    // A TICKET'S NUMBER IN TEXT: decimal digits, not 0, 64 bits.
    assert_eq!(number_text(ID), "9223372036854775815");
    assert_eq!(number_value(&number_text(ID)), Some(ID));
    assert_eq!(number_value("12"), Some(12));
    assert_eq!(number_value(&u64::MAX.to_string()), Some(u64::MAX));
    for bad in [
        "",
        "0",
        "012",
        "+12",
        "-1",
        " 12",
        "1e3",
        "0x0c",
        "c",
        "18446744073709551616",
        "000102030405060708090a0b0c0d0e0f",
    ] {
        assert_eq!(number_value(bad), None, "{bad}");
    }
}

#[test]
fn only_a_transfer_the_escrow_sent_is_a_step() {
    let (transfers, _) = a_deal(false);
    let read = |row: r_tokens::TransferRecord| entry_of(ESCROW, Transfer::of(&row));
    // The escrow's own release: a step, with what the escrow recorded.
    let release = read(transfers[1].clone());
    let What::Paid(e) = &release.what else {
        panic!("{release:?}")
    };
    assert_eq!(
        (e.step, e.by, e.held, e.buyer, e.agent, e.data.as_slice()),
        (step::RELEASE, ALICE, 700, ALICE, CAROL, &[1u8, 2, 3][..])
    );

    // A FORGERY: the seller deposits into its own released row with a
    // well-formed envelope that says the buyer released everything and
    // the ticket closed. It is a movement, with its memo, and no step.
    let forged = packed(step::RELEASE, ALICE, 0, ALICE, CAROL, (true, false), &[]);
    let forgery = read(transfer(
        20,
        own(BOB),
        released(BOB),
        1,
        "forged",
        &forged,
        BOB,
    ));
    assert_eq!(forgery.what, What::Moved);
    assert_eq!(
        (forgery.step(), forgery.closed(), forgery.disputed()),
        (None, false, false)
    );
    assert_eq!(forgery.transfer.as_ref().unwrap().memo, "forged");
    // The same bytes in a transfer between look-alike rows of somebody else's.
    let alike = read(transfer(
        21,
        (DAVE, BOB, KIND_HELD),
        (DAVE, BOB, KIND_RELEASED),
        1,
        "",
        &forged,
        DAVE,
    ));
    assert_eq!(alike.what, What::Moved);
    // And in one the escrow did send, but that touches no row of a ticket.
    let mut elsewhere = transfer(22, own(ESCROW), own(BOB), 1, "", &forged, ESCROW);
    elsewhere.to.tag = psibase::services::tokens::Tag(0);
    assert_eq!(read(elsewhere).what, What::Moved);
    // A party collecting has no envelope and is no step.
    assert_eq!(
        read(transfer(23, released(BOB), own(BOB), 300, "", "", BOB)).what,
        What::Moved
    );
    // The escrow's own transfer with data that is no envelope.
    assert_eq!(
        read(transfer(24, held(BOB), released(BOB), 1, "", "00", ESCROW)).what,
        What::Moved
    );
}

#[test]
fn the_history_is_both_sources_in_the_order_of_the_chains_events() {
    let (mut transfers, stepped) = a_deal(true);
    transfers.push(transfer(
        18,
        released(BOB),
        own(BOB),
        500,
        "thanks",
        "",
        BOB,
    ));
    transfers.reverse();
    let deals = read(&transfers, &stepped);
    assert_eq!(deals.len(), 1);
    let d = &deals[0];
    assert_eq!(
        (d.token, d.parties, d.expires, d.disputed, d.closed),
        (7, deal(), 5000, true, false)
    );
    let lines: Vec<(u64, Option<u8>)> = d.entries.iter().map(|e| (e.rowid, e.step())).collect();
    assert_eq!(
        lines,
        [
            (10, Some(step::OPEN)),
            (12, Some(step::RELEASE)),
            (14, Some(step::DISPUTE)),
            (16, Some(step::RESOLVE)),
            (17, Some(step::RESOLVE)),
            (18, None)
        ]
    );
    let What::Said(dispute) = &d.entries[2].what else {
        panic!()
    };
    assert_eq!(
        (dispute.by, dispute.memo.as_str(), dispute.data.as_slice()),
        (BOB, "where is the rest", &[10u8, 11][..])
    );
    // A list of `u8` is written as numbers by the events reader.
    let mut listed = said(14, &deal(), BOB, step::DISPUTE, true, false, "");
    listed["data"] = serde_json::json!([9, 255]);
    assert_eq!(
        stepped_from_json(&serde_json::Value::Array(vec![listed.clone()]).to_string()).unwrap()[0]
            .data,
        [9, 255]
    );
    listed["data"] = serde_json::json!([256]);
    assert!(stepped_from_json(&serde_json::Value::Array(vec![listed]).to_string()).is_err());
}

#[test]
fn a_forged_envelope_in_somebody_elses_transfer_is_not_shown_as_a_step() {
    let (mut transfers, stepped) = a_deal(false);
    let forged = packed(step::RELEASE, ALICE, 0, ALICE, CAROL, (true, true), &[]);
    transfers.push(transfer(
        13,
        own(BOB),
        released(BOB),
        1,
        "forged",
        &forged,
        BOB,
    ));
    // A forged OPENING by a stranger that names itself the buyer.
    transfers.push(transfer(
        15,
        own(DAVE),
        held(BOB),
        1,
        "mine",
        &packed(step::OPEN, DAVE, 1, DAVE, CAROL, (false, true), &[]),
        DAVE,
    ));
    let deals = read(&transfers, &stepped);
    assert_eq!(deals.len(), 1, "a forged opening starts no deal");
    let d = &deals[0];
    assert!(!d.disputed && !d.closed, "a forgery's flags change nothing");
    let lines = history(Some(ALICE), None, &deals).unwrap();
    let shown: Vec<(u64, Option<u8>, &str)> = lines
        .iter()
        .map(|e| {
            (
                e.rowid,
                e.step(),
                e.transfer.as_ref().unwrap().memo.as_str(),
            )
        })
        .collect();
    // Both are there as movements of the ticket's rows, with their
    // memos, and neither as a step.
    assert_eq!(
        shown,
        [
            (10, Some(step::OPEN), "a bicycle"),
            (12, Some(step::RELEASE), "first half"),
            (13, None, "forged"),
            (15, None, "mine")
        ]
    );
    // The forgery's "disputed" flag does not let the agent in.
    assert_eq!(history(Some(CAROL), None, &deals), None);
    assert_eq!(history(Some(DAVE), None, &deals), None);
}

#[test]
fn the_agent_is_refused_before_a_dispute_and_answered_after_and_a_stranger_never() {
    // An open ticket: the row says who reads.
    let (transfers, stepped) = a_deal(false);
    let before = read(&transfers, &stepped);
    let open = Some((deal(), false));
    assert_eq!(
        history(Some(CAROL), open, &before),
        None,
        "the agent before a dispute"
    );
    let picked = pick(Some(CAROL), open, &before).unwrap();
    assert_eq!(
        (picked.access, picked.open),
        (Access::Brief, true),
        "it is told it is the agent, and no more"
    );
    assert_eq!(history(Some(ALICE), open, &before).unwrap().len(), 2);
    assert_eq!(history(Some(BOB), open, &before).unwrap().len(), 2);
    assert_eq!(history(Some(DAVE), open, &before), None, "a stranger");
    assert_eq!(pick(Some(DAVE), open, &before), None);
    assert_eq!(history(None, open, &before), None, "nobody signed in");

    let (transfers, stepped) = a_deal(true);
    let after = read(&transfers, &stepped);
    let open = Some((deal(), true));
    // From the dispute on the agent reads the whole history, the earlier steps too.
    assert_eq!(history(Some(CAROL), open, &after).unwrap().len(), 5);
    assert_eq!(
        history(Some(DAVE), open, &after),
        None,
        "a stranger, disputed or not"
    );
    assert_eq!(pick(Some(DAVE), open, &after), None);
}

#[test]
fn a_finished_tickets_readers_are_decided_from_its_events() {
    // Never disputed, finished: the row is gone.
    let (mut transfers, mut stepped) = a_deal(false);
    transfers.push(transfer(
        20,
        held(BOB),
        released(BOB),
        700,
        "the rest",
        &packed(step::RELEASE, ALICE, 0, ALICE, CAROL, (false, false), &[]),
        ESCROW,
    ));
    transfers.push(transfer(21, released(BOB), own(BOB), 1000, "", "", BOB));
    stepped.push(said(22, &deal(), BOB, step::FINISH, false, true, ""));
    let done = read(&transfers, &stepped);
    assert_eq!(done.len(), 1);
    assert!(done[0].closed && !done[0].disputed);
    assert_eq!(history(Some(ALICE), None, &done).unwrap().len(), 5);
    assert_eq!(history(Some(BOB), None, &done).unwrap().len(), 5);
    let agent = pick(Some(CAROL), None, &done).unwrap();
    assert_eq!((agent.access, agent.open), (Access::Brief, false));
    assert_eq!(
        history(Some(CAROL), None, &done),
        None,
        "the agent of a ticket that was never disputed"
    );
    assert_eq!(pick(Some(DAVE), None, &done), None);
    // An id nobody ever used answers as a refusal does.
    assert_eq!(pick(Some(ALICE), None, &[]), None);
    assert_eq!(history(Some(ALICE), None, &[]), None);

    // Disputed, then resolved and closed: the agent reads it afterwards.
    let (mut transfers, stepped) = a_deal(true);
    transfers.push(transfer(30, released(BOB), own(BOB), 500, "", "", BOB));
    let done = read(&transfers, &stepped);
    assert_eq!(pick(Some(CAROL), None, &done).unwrap().access, Access::Full);
    assert_eq!(history(Some(CAROL), None, &done).unwrap().len(), 6);
    assert_eq!(history(Some(DAVE), None, &done), None);
}

#[test]
fn events_of_other_parties_under_one_number_do_not_open_the_earlier_deal_to_them() {
    // (THE ESCROW GIVES NO NUMBER TWICE, so its events never say this.
    // What a reader is given does not rest on that: it is decided by the
    // parties of the deal an event belongs to.)
    // alice and bob's deal, never disputed, refunded and closed. Its
    // agent carol knows the number; say a deal of her own were recorded
    // under it, with dave as the seller and erin as the agent.
    let erin = account!("erin").value;
    let (mut transfers, mut stepped) = a_deal(false);
    transfers.push(transfer(
        20,
        held(BOB),
        released(ALICE),
        700,
        "sorry",
        &packed(step::REFUND, BOB, 0, ALICE, CAROL, (true, false), &[]),
        ESCROW,
    ));
    transfers.push(transfer(
        30,
        funding(CAROL),
        held(DAVE),
        5,
        "mine now",
        &packed(step::OPEN, CAROL, 5, CAROL, erin, (false, false), &[]),
        ESCROW,
    ));
    let second = Parties {
        buyer: CAROL,
        seller: DAVE,
        agent: erin,
    };
    stepped.push(said(
        31,
        &second,
        DAVE,
        step::DISPUTE,
        true,
        false,
        "a dispute of the second deal",
    ));
    // alice collects her refund of the FIRST deal after the second opened.
    transfers.push(transfer(
        32,
        released(ALICE),
        own(ALICE),
        700,
        "",
        "",
        ALICE,
    ));
    let deals = read(&transfers, &stepped);
    assert_eq!(deals.len(), 2);
    assert_eq!(
        (deals[0].parties, deals[0].closed, deals[0].disputed),
        (deal(), true, false)
    );
    assert_eq!((deals[1].parties, deals[1].disputed), (second, true));

    let open = Some((second, true));
    // carol reads her own deal, and not a line of the one she was only the agent of.
    let hers: Vec<u64> = history(Some(CAROL), open, &deals)
        .unwrap()
        .iter()
        .map(|e| e.rowid)
        .collect();
    assert_eq!(hers, [30, 31]);
    let theirs: Vec<u64> = history(Some(DAVE), open, &deals)
        .unwrap()
        .iter()
        .map(|e| e.rowid)
        .collect();
    assert_eq!(theirs, [30, 31]);
    assert_eq!(
        history(Some(erin), open, &deals).unwrap().len(),
        2,
        "the second deal's agent, once it is disputed"
    );
    // alice and bob still read theirs, with alice's late collecting in it, and nothing of the second.
    let first: Vec<u64> = history(Some(ALICE), open, &deals)
        .unwrap()
        .iter()
        .map(|e| e.rowid)
        .collect();
    assert_eq!(first, [10, 12, 20, 32]);
    let picked = pick(Some(BOB), open, &deals).unwrap();
    assert_eq!(
        (picked.access, picked.open, picked.deal.unwrap().parties),
        (Access::Full, false, deal())
    );
    // The second deal's dispute does not make the first deal's agent a reader of the first.
    // (carol is answered as the buyer of the second, which is the later deal she reads.)
    assert_eq!(
        pick(Some(CAROL), None, &deals[..1]).unwrap().access,
        Access::Brief
    );
}

#[test]
fn a_ticket_whose_token_stored_no_transfers_is_read_from_the_escrows_own_events() {
    let stepped = vec![
        said(
            14,
            &deal(),
            ALICE,
            step::DISPUTE,
            true,
            false,
            "it never came",
        ),
        said(15, &deal(), ALICE, step::PROPOSE, true, false, "half"),
    ];
    let deals = read(&[], &stepped);
    assert_eq!(deals.len(), 1);
    assert_eq!(
        (deals[0].parties, deals[0].disputed, deals[0].entries.len()),
        (deal(), true, 2)
    );
    assert_eq!(
        history(Some(CAROL), Some((deal(), true)), &deals)
            .unwrap()
            .len(),
        2
    );
    // An open ticket with no stored event at all: an empty history for those who read it.
    assert_eq!(
        history(Some(ALICE), Some((deal(), false)), &[]),
        Some(&[][..])
    );
    assert_eq!(history(Some(DAVE), Some((deal(), false)), &[]), None);
}

fn row(token: u32, beneficiary: u64, kind: u8, tag: u64, amount: u64) -> Row {
    Row {
        token,
        beneficiary,
        kind,
        tag,
        amount,
    }
}

/// `waiting`'s walk over a whole list, a page of `size` at a time.
fn walk(list: &[Row], account: u64, size: usize) -> (Vec<Row>, usize) {
    let mut list = list.to_vec();
    list.sort_by_key(|r| (r.token, r.beneficiary, r.kind, r.tag));
    let (mut found, mut reads) = (Vec::new(), 0);
    let mut seek = Some((0, account, KIND_RELEASED, 0));
    while let Some(asked) = seek {
        reads += 1;
        assert!(reads < 100, "the walk does not end");
        let rest: Vec<Row> = list
            .iter()
            .filter(|r| (r.token, r.beneficiary, r.kind, r.tag) > asked)
            .cloned()
            .collect();
        let page = &rest[..rest.len().min(size)];
        let (mine, next) = next_seek(account, asked, page, rest.len() > size);
        assert!(next.is_none_or(|n| n > asked), "each read is further on");
        found.extend(mine);
        seek = next;
    }
    (found, reads)
}

#[test]
fn what_waits_for_an_account_is_found_across_tokens_in_a_read_for_each_token() {
    let mut three = [ALICE, BOB, DAVE];
    three.sort();
    let [lo, mid, hi] = three;
    let list = vec![
        row(1, lo, KIND_RELEASED, 9, 1),
        row(1, mid, KIND_HELD, 1, 50),
        row(1, mid, KIND_RELEASED, 1, 11),
        row(1, mid, KIND_RELEASED, 2, 12),
        row(1, mid, KIND_RELEASED, 3, 13),
        row(1, hi, KIND_RELEASED, 1, 2),
        // Token 2: nothing of the account's; its rows are all before, or all after.
        row(2, lo, KIND_HELD, 4, 3),
        row(3, hi, KIND_HELD, 4, 3),
        // Token 5: the account's row is the token's first.
        row(5, mid, KIND_RELEASED, 7, 14),
        row(9, lo, KIND_HELD, 1, 1),
        row(9, mid, 18, 1, 99),
        row(9, mid, KIND_RELEASED, 8, 15),
    ];
    for size in [1, 2, 3, 20] {
        let (found, reads) = walk(&list, mid, size);
        let amounts: Vec<u64> = found.iter().map(|r| r.amount).collect();
        assert_eq!(amounts, [11, 12, 13, 14, 15], "pages of {size}");
        assert!(reads <= 12, "{reads} reads with pages of {size}");
    }
    assert_eq!(walk(&list, account!("zed").value, 20).0, []);
    assert_eq!(walk(&[], mid, 20), (vec![], 1));
}

#[test]
fn small_things() {
    assert_eq!(page_size(None), 50);
    assert_eq!(page_size(Some(7)), 7);
    assert_eq!(page_size(Some(100_000)), 50);
    assert_eq!(page_size(Some(-1)), 0);
    assert_eq!(step_name(step::OPEN), "open");
    assert_eq!(step_name(step::FINISH), "finish");
    assert_eq!(step_name(200), "unknown");
    let request = |headers: Vec<psibase::HttpHeader>| psibase::HttpRequest {
        host: "escrow.psibase.localhost".into(),
        method: "POST".into(),
        target: "/graphql".into(),
        contentType: "application/graphql".into(),
        headers,
        body: Vec::new().into(),
    };
    assert!(!came_through_another_app(&request(vec![])));
    assert!(came_through_another_app(&request(vec![
        psibase::HttpHeader::new("x-psibase-via", "storeapp")
    ])));
}
