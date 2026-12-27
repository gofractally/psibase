//! This is the example from the book, but loaded with
//! doc strings to test the [psibase::service] macro's
//! handling of them.

/// The UI events of the service: declarations only (see
/// `psibase::ui_events`). In an app this enum is in a crate of its own,
/// which the service and its client plugin both use.
pub mod ui {
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq)]
    pub enum ExampleUi {
        /// The service stopped taking moves.
        #[bit(0)]
        Paused,
        /// `amount` of `token_id` moved from `from` to `to`: one
        /// operation, sent once to both accounts.
        #[bit(3)]
        Transferred {
            token_id: u32,
            from: AccountNumber,
            to: AccountNumber,
            amount: u64,
            /// (added later: an older plugin skips it)
            memo: Option<String>,
        },
    }
}

/// This service adds and multiplies `i32` numbers.
///
/// This is where a detailed description would go.
#[psibase::service(name = "example", ui_events = "crate::ui::ExampleUi")]
mod service {
    use psibase::*;

    /// Tells both accounts of a move, as one UI event.
    #[action]
    fn moved(token_id: u32, from: AccountNumber, to: AccountNumber, amount: u64) {
        crate::ui::ExampleUi::Transferred {
            token_id,
            from,
            to,
            amount,
            memo: None,
        }
        .emit(&[from, to]);
    }

    /// The notify mark (gofractally/psibase#2853), where it is allowed and
    /// where it is not, as five events of the move in this order: to `to`
    /// with the mark of step `soon` (`emit_ui_event_notify`); to everybody
    /// with the same mark written in; to `to` with the how-soon bits and
    /// no notify bit; to `to` with the spare bit; and, as a HISTORY event
    /// to `to`, with the mark. (The C++ test service's `notify` emits the
    /// same five.)
    #[action]
    fn moved_notify(token_id: u32, from: AccountNumber, to: AccountNumber, amount: u64, soon: u8) {
        let event = crate::ui::ExampleUi::Transferred {
            token_id,
            from,
            to,
            amount,
            memo: None,
        };
        let bit = 1u64 << event.ui_event_bit();
        let data = event.into_data();
        emit_ui_event_notify(bit, &[to], &data, soon);
        let mark = ui_event_mark(soon);
        let raw = |kind: u32, readers: Option<&[AccountNumber]>, written: u64| {
            let packed = pack_history_event(readers, written, &data);
            unsafe { native_raw::emitEvent(kind, packed.as_ptr(), packed.len() as u32) }
        };
        raw(0, None, bit | mark);
        raw(0, Some(&[to]), bit | (mark & UI_EVENT_SOON_BITS));
        raw(0, Some(&[to]), bit | (1 << 59));
        raw(1, Some(&[to]), bit | mark);
    }

    /// Tells everybody that the service is paused.
    #[action]
    fn pause() {
        crate::ui::ExampleUi::Paused.emit_public();
    }

    /// Add two numbers together.
    ///
    /// See also [Self::multiply].
    #[action]
    fn add(a: i32, b: i32) -> i32 {
        a + b
    }

    /// Multiplies two numbers together.
    ///
    /// See also [Self::add].
    #[action]
    fn multiply(a: i32, b: i32) -> i32 {
        a * b
    }

    /// Runs `count` generated cases of one 128-bit operation and returns
    /// the high and low word of each result. See [crate::wide] for the
    /// operations and the case generator.
    #[action]
    fn wide(op: u8, seed: u64, count: u32) -> Vec<u64> {
        let mut state = seed;
        let mut out = Vec::with_capacity(2 * count as usize);
        for _ in 0..count {
            let [a_hi, a_lo, b_hi, b_lo] = crate::wide::case(&mut state);
            let r = crate::wide::apply(op, a_hi, a_lo, b_hi, b_lo);
            out.push((r >> 64) as u64);
            out.push(r as u64);
        }
        out
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_simple_ui::<Wrapper>(&request)
    }
}

/// 128-bit arithmetic as the compiler generates it for a service.
///
/// Services are built with the wasm wide-arithmetic feature when the compiler
/// is new enough (see cargo-psibase), which turns these operations into
/// `i64.add128`, `i64.sub128` and `i64.mul_wide_s/u`. One rustc release
/// generated wrong code for them. The test below runs each operation inside
/// the service and checks the answers against arithmetic done in 32-bit limbs,
/// which does not use those instructions.
pub mod wide {
    pub const ADD: u8 = 0;
    pub const SUB: u8 = 1;
    pub const MUL: u8 = 2;
    pub const MUL_WIDE_U: u8 = 3;
    pub const MUL_WIDE_S: u8 = 4;
    pub const DIV: u8 = 5;
    pub const REM: u8 = 6;

    const EDGES: [u64; 12] = [
        0,
        1,
        2,
        0xffff_ffff,
        0x1_0000_0000,
        0x7fff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0x8000_0000_0000_0001,
        0xffff_ffff_0000_0000,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffff,
        0x0123_4567_89ab_cdef,
    ];

    fn next(state: &mut u64) -> u64 {
        // splitmix64
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn word(state: &mut u64) -> u64 {
        let r = next(state);
        if r & 1 == 0 {
            EDGES[((r >> 1) % EDGES.len() as u64) as usize]
        } else {
            next(state)
        }
    }

    /// The next case: `[a_hi, a_lo, b_hi, b_lo]`. `b` is never zero.
    pub fn case(state: &mut u64) -> [u64; 4] {
        let mut c = [word(state), word(state), word(state), word(state)];
        if c[2] == 0 && c[3] == 0 {
            c[3] = 1;
        }
        c
    }

    #[inline(never)]
    pub fn apply(op: u8, a_hi: u64, a_lo: u64, b_hi: u64, b_lo: u64) -> u128 {
        let a = ((a_hi as u128) << 64) | a_lo as u128;
        let b = ((b_hi as u128) << 64) | b_lo as u128;
        match op {
            ADD => a.wrapping_add(b),
            SUB => a.wrapping_sub(b),
            MUL => a.wrapping_mul(b),
            MUL_WIDE_U => (a_lo as u128) * (b_lo as u128),
            MUL_WIDE_S => ((a_lo as i64 as i128) * (b_lo as i64 as i128)) as u128,
            DIV => a / b,
            REM => a % b,
            _ => panic!("unknown operation"),
        }
    }
}

#[cfg(test)]
mod wide_reference {
    //! 128-bit values as four 32-bit limbs, least significant first.
    pub type Limbs = [u32; 4];

    pub fn limbs(hi: u64, lo: u64) -> Limbs {
        [lo as u32, (lo >> 32) as u32, hi as u32, (hi >> 32) as u32]
    }

    pub fn add(a: Limbs, b: Limbs) -> Limbs {
        let mut r = [0u32; 4];
        let mut carry = 0u64;
        for i in 0..4 {
            let t = a[i] as u64 + b[i] as u64 + carry;
            r[i] = t as u32;
            carry = t >> 32;
        }
        r
    }

    pub fn neg(a: Limbs) -> Limbs {
        add([!a[0], !a[1], !a[2], !a[3]], [1, 0, 0, 0])
    }

    pub fn sub(a: Limbs, b: Limbs) -> Limbs {
        add(a, neg(b))
    }

    /// The low 128 bits of the product.
    pub fn mul(a: Limbs, b: Limbs) -> Limbs {
        let mut r = [0u32; 4];
        for i in 0..4 {
            let mut carry = 0u64;
            for j in 0..4 - i {
                let t = a[i] as u64 * b[j] as u64 + r[i + j] as u64 + carry;
                r[i + j] = t as u32;
                carry = t >> 32;
            }
        }
        r
    }

    pub fn less(a: Limbs, b: Limbs) -> bool {
        for i in (0..4).rev() {
            if a[i] != b[i] {
                return a[i] < b[i];
            }
        }
        false
    }
}

#[psibase::test_case(packages("test_contract"))]
fn wide_arithmetic(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::*;
    use wide_reference::*;
    const SEED: u64 = 0x5eed_0123_4567_89ab;
    const COUNT: u32 = 4000;

    let run = |op: u8| -> Result<Vec<Limbs>, psibase::Error> {
        let words = Wrapper::push(&chain).wide(op, SEED, COUNT).get()?;
        assert_eq!(words.len(), 2 * COUNT as usize);
        Ok(words.chunks(2).map(|w| limbs(w[0], w[1])).collect())
    };
    let sum = run(wide::ADD)?;
    let difference = run(wide::SUB)?;
    let product = run(wide::MUL)?;
    let wide_u = run(wide::MUL_WIDE_U)?;
    let wide_s = run(wide::MUL_WIDE_S)?;
    let quotient = run(wide::DIV)?;
    let remainder = run(wide::REM)?;

    let mut state = SEED;
    for i in 0..COUNT as usize {
        let [a_hi, a_lo, b_hi, b_lo] = wide::case(&mut state);
        let (a, b) = (limbs(a_hi, a_lo), limbs(b_hi, b_lo));
        let case = format!("case {i}: a={a_hi:016x}{a_lo:016x} b={b_hi:016x}{b_lo:016x}");

        assert_eq!(sum[i], add(a, b), "add, {case}");
        assert_eq!(difference[i], sub(a, b), "sub, {case}");
        assert_eq!(product[i], mul(a, b), "mul, {case}");
        assert_eq!(
            wide_u[i],
            mul(limbs(0, a_lo), limbs(0, b_lo)),
            "unsigned widening mul, {case}"
        );

        // Sign-extend each operand to 128 bits; the low 128 bits of that
        // product are the signed 64x64 product.
        let extend = |x: u64| limbs(if (x as i64) < 0 { u64::MAX } else { 0 }, x);
        assert_eq!(
            wide_s[i],
            mul(extend(a_lo), extend(b_lo)),
            "signed widening mul, {case}"
        );

        // a == q * b + r with r < b and q * b <= a identifies q and r.
        assert!(less(remainder[i], b), "remainder not below divisor, {case}");
        assert_eq!(add(mul(quotient[i], b), remainder[i]), a, "div/rem, {case}");
        assert!(!less(a, mul(quotient[i], b)), "quotient too large, {case}");
    }
    Ok(())
}

/// A service emits a declared UI event and a reader decodes the same
/// value from what the node holds; the schema lists the events.
#[psibase::test_case(packages("test_contract"))]
fn ui_events_declared_once(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::ui::ExampleUi;
    use psibase::*;
    let (alice, bob) = (account!("alice"), account!("bob"));
    Wrapper::push(&chain).moved(7, alice, bob, 5).get()?;
    Wrapper::push(&chain).pause().get()?;
    chain.start_block();
    let events: Vec<UnpackedEvent> = chain
        .take_events()
        .iter()
        .filter(|e| e.service == SERVICE && e.kind == 0)
        .map(|e| unpack_event(&e.event).expect("a UI event"))
        .collect();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0].readers, Some(vec![alice, bob]));
    assert_eq!(events[0].service, SERVICE);
    assert_eq!(events[0].r#type & UI_EVENT_TYPE_BITS, 1 << 3);
    assert_eq!(
        ExampleUi::decode(events[0].r#type, &events[0].data),
        Some(ExampleUi::Transferred {
            token_id: 7,
            from: alice,
            to: bob,
            amount: 5,
            memo: None
        })
    );
    assert_eq!(events[1].readers, None);
    assert_eq!(
        ExampleUi::decode(events[1].r#type, &events[1].data),
        Some(ExampleUi::Paused)
    );
    // A bit the declaration does not have, and data that is not the record
    assert_eq!(ExampleUi::decode(1 << 4, &events[0].data), None);
    assert_eq!(ExampleUi::decode(1 << 3, b"x"), None);
    assert_eq!(ExampleUi::MASK, 1 | 1 << 3);

    let ui = Wrapper::ui_events_schema().expect("the service names its UI events");
    assert_eq!(ui.service, SERVICE);
    assert_eq!(
        ui.events
            .iter()
            .map(|e| (e.bit, e.name.as_str()))
            .collect::<Vec<_>>(),
        vec![(0, "Paused"), (3, "Transferred")]
    );
    Ok(())
}

/// The notify mark (gofractally/psibase#2853), from a service on a chain:
/// the node keeps it on a UI event with named readers and nowhere else.
/// (The C++ test of the same name, `test_emitted_events.cpp`, expects the
/// same types of the same five events.)
#[psibase::test_case(packages("test_contract"))]
fn the_notify_mark_is_kept_only_on_a_ui_event_with_named_readers(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::*;
    let (alice, bob) = (account!("alice"), account!("bob"));
    Wrapper::push(&chain)
        .moved_notify(7, alice, bob, 5, 4)
        .get()?;
    // A step there is not is refused by the SDK before anything is
    // emitted (the C++ test service is held to the same words).
    for soon in [16, 255] {
        Wrapper::push(&chain)
            .moved_notify(7, alice, bob, 5, soon)
            .match_error("a UI event's how-soon step is 0 to 15")?;
    }
    chain.start_block();
    let events: Vec<(u32, UnpackedEvent)> = chain
        .take_events()
        .iter()
        .filter(|e| e.service == SERVICE)
        .map(|e| (e.kind, unpack_event(&e.event).expect("an event")))
        .collect();
    assert_eq!(events.len(), 5, "{events:?}");
    let (ui, history) = (UI_EVENT_KIND_BIT, 1u64 << 57);
    let bit = 1u64 << 3;
    // On a UI event with named readers: kept, with its how-soon bits
    assert_eq!(events[0].0, 0);
    assert_eq!(events[0].1.readers, Some(vec![bob]));
    assert_eq!(events[0].1.r#type, bit | ui | ui_event_mark(4));
    assert_eq!(events[0].1.r#type, bit | ui | (1 << 58) | (4 << 60));
    assert_eq!(ui_event_soon(events[0].1.r#type), Some(4));
    // (and it decodes as the event it is)
    assert_eq!(
        crate::ui::ExampleUi::decode(events[0].1.r#type, &events[0].1.data),
        Some(crate::ui::ExampleUi::Transferred {
            token_id: 7,
            from: alice,
            to: bob,
            amount: 5,
            memo: None
        })
    );
    // On a public UI event: dropped
    assert_eq!(events[1].1.readers, None);
    assert_eq!(events[1].1.r#type, bit | ui);
    // The how-soon bits without the notify bit: dropped
    assert_eq!(events[2].1.r#type, bit | ui);
    // The spare bit: dropped
    assert_eq!(events[3].1.r#type, bit | ui);
    // On a history event, named readers or not: dropped
    assert_eq!(events[4].0, 1);
    assert_eq!(events[4].1.readers, Some(vec![bob]));
    assert_eq!(events[4].1.r#type, bit | history);
    assert_eq!(ui_event_soon(events[4].1.r#type), None);
    Ok(())
}

/// A query is answered as of an earlier block exactly
/// (`Chain::graphql_at`): what it said when that block was the head,
/// whatever was pushed since; a block that is not kept is refused.
#[psibase::test_case(packages("test_contract"))]
fn a_query_as_of_an_earlier_block(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::*;
    use serde_json::Value;
    let head = |chain: &psibase::Chain| {
        chain
            .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
            .unwrap()
            .unwrap()
            .head
            .unwrap()
            .header
            .blockNum
    };
    let query = r#"query { getAccount(accountName: "asofalice") { accountNum } }"#;
    let held = |reply: &Value| !reply["data"]["getAccount"].is_null();
    let service = account!("accounts");

    chain.finish_block();
    let before = head(&chain);
    chain.new_account(account!("asofalice"))?;
    chain.finish_block();
    let after = head(&chain);
    assert!(after > before);
    chain.start_block();
    chain.finish_block();

    let now: Value = chain.graphql(service, query)?;
    assert!(held(&now), "{now}");
    let then: Value = chain.graphql_at(before, service, query)?;
    assert!(then["errors"].is_null(), "{then}");
    assert!(!held(&then), "as of block {before}: {then}");
    let since: Value = chain.graphql_at(after, service, query)?;
    assert!(held(&since), "as of block {after}: {since}");
    // (asking as of a block changes nothing: the head still answers)
    let now: Value = chain.graphql(service, query)?;
    assert!(held(&now), "{now}");

    // The same as a signed-in account: its token goes with the request.
    let token = chain.login(account!("asofalice"), service)?;
    let since: Value = chain.graphql_at_auth(after, service, query, &token)?;
    assert!(held(&since), "as of block {after}, signed in: {since}");
    let then: Value = chain.graphql_at_auth(before, service, query, &token)?;
    assert!(then["errors"].is_null(), "{then}");
    assert!(!held(&then), "as of block {before}, signed in: {then}");

    // A block the chain has not reached is refused, not answered from
    // another one.
    let refused = chain
        .graphql_at::<Value>(head(&chain) + 1000, service, query)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("is not kept"), "{refused}");
    Ok(())
}

#[psibase::test_case(packages("test_contract"))]
fn test1(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::*;
    assert_eq!(Wrapper::push(&chain).add(3, 4).get()?, 7);
    assert_eq!(Wrapper::push(&chain).multiply(3, 4).get()?, 12);

    println!("{}", Wrapper::push(&chain).add(9, 8).trace);

    Ok(())
}

/// A test reads a block's header by its number
/// (`Chain::block_header_bytes`, `block_header`, `block_header_hashed`)
/// without knowing the form of a row of the block log.
#[psibase::test_case(packages("test_contract"))]
fn block_headers_by_number(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::*;
    assert_eq!(Wrapper::push(&chain).add(3, 4).get()?, 7);
    chain.start_block();
    chain.start_block();

    let head = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
        .head
        .unwrap();
    let mut next = head.blockId;
    let mut number = head.header.blockNum;
    assert!(number >= 4);
    // Every block of the log, from the head back to the first: its header
    // is the block's, by its id, and each names the one before it.
    while number >= 2 {
        let bytes = chain
            .block_header_bytes(number)
            .expect("a block of the log");
        let header = chain.block_header(number).unwrap();
        assert_eq!(psio::to_pssz(&header), bytes);
        assert_eq!(header.blockNum, number);
        assert_eq!(block_id(&header), next);
        assert_eq!(packed_header_block_id(&bytes).unwrap(), next);
        let hashed = chain.block_header_hashed(number).unwrap();
        assert_eq!(
            hashed,
            psio::to_pssz(&BlockHeader {
                authCode: None,
                ..header.clone()
            })
        );
        assert_eq!(packed_header_block_id(&hashed).unwrap(), next);
        next = header.previous;
        number -= 1;
    }
    assert_eq!(next, Checksum256::default());
    assert!(chain.block_header_bytes(head.header.blockNum + 1).is_none());
    assert!(chain.block_header(1).is_none());
    Ok(())
}

// THE TESTER'S OWN CHAIN (`psibase::Chain`), on a chain that needs no
// package: its one service is a `transact` that takes every transaction
// and does nothing.

/// A chain whose first block stores that `transact`, and a block being
/// built after it. The module (a service must export `called`, and
/// `psibase_alloc` to be handed its arguments):
/// (module (memory (export "memory") 1)
///         (func (export "psibase_alloc") (param i32) (result i32)
///           (i32.const 1024))
///         (func (export "called") (param i64 i64 i64 i32 i32))
///         (func (export "processTransaction") (param i32 i32)))
#[cfg(test)]
fn bare_chain() -> psibase::Chain {
    use psibase::*;
    const TRANSACT: &[u8] = b"\0asm\x01\0\0\0\
        \x01\x13\x03\x60\x01\x7f\x01\x7f\x60\x05\x7e\x7e\x7e\x7f\x7f\0\x60\x02\x7f\x7f\0\
        \x03\x04\x03\0\x01\x02\
        \x05\x03\x01\0\x01\
        \x07\x38\x04\x06memory\x02\0\x0dpsibase_alloc\0\0\x06called\0\x01\
        \x12processTransaction\0\x02\
        \x0a\x0d\x03\x05\0\x41\x80\x08\x0b\x02\0\x0b\x02\0\x0b";
    let chain = Chain::new();
    let boot = GenesisActionData {
        memo: String::new(),
        services: vec![GenesisService::of_module(
            TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            TRANSACT,
        )],
        debug: None,
    };
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&boot).into(),
                ..Default::default()
            }],
            claims: Vec::new(),
        })
        .unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    });
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    chain.start_block();
    chain
}

/// A TEST KEEPS WHAT IT WROTE BETWEEN BLOCKS (`Chain::commit_state`). A
/// row a test writes into a chain's state while no block is being built
/// is there until the chain's next block starts, which starts from the
/// head again. `commit_state` makes what was written the head's state, so
/// the next block starts on it.
///
/// OF THE CHAIN IT IS CALLED ON, and of no other: with two chains that
/// each hold a row not yet kept, the one whose `commit_state` is called
/// keeps its row and the other loses its own, whichever of the two it is.
///
/// THE FAULT THIS CATCHES: a `commit_state` that does not reach the
/// tester (the row is gone when the next block starts, as the row that
/// was not committed is), or that reaches it for another chain than its
/// own: the first made, the last made, the one selected (one of the two
/// directions keeps the wrong chain's row).
#[test]
fn a_row_written_between_blocks_is_kept_by_commit_state() {
    use psibase::*;
    let mut chain = bare_chain();
    let mut other = bare_chain();
    let key = (account!("nobody"), 7u16);
    let read = |chain: &Chain| chain.kv_get::<u32, _>(DbId::Service, &key).unwrap();

    // Written and not committed: the next block does not have it.
    chain.finish_block();
    chain.kv_put(DbId::Service, &key, &1u32);
    assert_eq!(read(&chain), Some(1));
    chain.start_block();
    assert_eq!(read(&chain), None, "a row that was not committed");

    // Written and committed: the next block starts on it, and the blocks
    // after that one.
    chain.finish_block();
    chain.kv_put(DbId::Service, &key, &2u32);
    chain.commit_state();
    chain.start_block();
    assert_eq!(read(&chain), Some(2), "a row that was committed");
    chain.start_block();
    assert_eq!(read(&chain), Some(2));

    // Two chains, each with a row written and not yet kept: the first
    // made is committed,
    chain.finish_block();
    other.finish_block();
    chain.kv_put(DbId::Service, &key, &3u32);
    other.kv_put(DbId::Service, &key, &4u32);
    chain.commit_state();
    chain.start_block();
    other.start_block();
    assert_eq!(read(&chain), Some(3), "the chain that was committed");
    assert_eq!(read(&other), None, "the chain that was not");
    // then the other one.
    chain.finish_block();
    other.finish_block();
    chain.kv_put(DbId::Service, &key, &5u32);
    other.kv_put(DbId::Service, &key, &6u32);
    other.commit_state();
    chain.start_block();
    other.start_block();
    assert_eq!(read(&chain), Some(3), "the chain that was not committed");
    assert_eq!(read(&other), Some(6), "the chain that was");
}

/// The chain's head, as its own status row has it.
#[cfg(test)]
fn head_of(chain: &psibase::Chain) -> psibase::BlockInfo {
    use psibase::*;
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .expect("a status row")
        .head
        .expect("a head")
}

/// AFTER `finish_block` A TEST SIGNS FOR THE CHAIN'S HEAD. What a test
/// signs a transaction for (`Chain::signing_head`) is the head of its
/// chain: the block before the one being built while one is being built,
/// and the block just finished once the test has finished it.
///
/// THE FAULT THIS CATCHES: the tester answering, after `finish_block`,
/// the head it read when the block was started, which is one block behind
/// the chain's.
#[test]
fn after_finish_block_the_signing_head_is_the_chains_head() {
    use psibase::*;
    let chain = bare_chain();
    let signing = |chain: &Chain| chain.signing_head().expect("a head");
    let of = |head: &BlockInfo| {
        SigningHead::of_block(
            head.header.blockNum,
            &head.blockId,
            seconds_of(head.header.time),
            claim_gas::DEFAULT_PAIR,
        )
    };

    // While a block is being built the head is the block before it.
    let before = head_of(&chain);
    assert_eq!(signing(&chain), of(&before));

    // Finished, that block is the head.
    chain.finish_block();
    let head = head_of(&chain);
    assert_eq!(head.header.blockNum, before.header.blockNum + 1);
    assert_eq!(head.header.previous, before.blockId);
    assert_eq!(signing(&chain), of(&head), "after finish_block");
    // (finishing where no block is being built changes nothing)
    chain.finish_block();
    assert_eq!(signing(&chain), of(&head));

    // The next block is built on it.
    chain.start_block();
    assert_eq!(head_of(&chain).blockId, head.blockId);
    assert_eq!(signing(&chain), of(&head));
}

/// A bare chain of TWO PRODUCERS, and a block being built on it. On a
/// chain of one producer the node writes what a block names as committed
/// itself (the block's own number); only where there are more does a
/// header carry the number the tester passes when it starts the block.
/// The two are written into the status row between blocks: this chain has
/// no service that could set them.
#[cfg(test)]
fn bare_chain_of_two_producers() -> psibase::Chain {
    use psibase::*;
    let mut chain = bare_chain();
    chain.finish_block();
    let mut status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .expect("a status row");
    assert!(status.consensus.next.is_none());
    let producer = |name| Producer {
        name,
        auth: Claim::default(),
        finality: None,
    };
    status.consensus.current.data = ConsensusData::CftConsensus(CftConsensus {
        producers: vec![
            producer(account!("firstprod")),
            producer(account!("secondprod")),
        ],
    });
    chain.kv_put(StatusRow::DB, &status_key(), &status);
    chain.commit_state();
    chain.start_block();
    chain
}

/// A BLOCK THE TEST FINISHES IS THE BLOCK THE NEXT START WOULD HAVE
/// FINISHED. `start_block` finishes a block being built; a test that
/// calls `finish_block` first gets the same blocks, header for header.
/// In particular each names as committed the block it named before: the
/// one before the head it was built on. (The chains are of two producers:
/// a header of a chain of one does not carry the number the tester
/// passes, so there this could not see it.)
///
/// THE FAULT THIS CATCHES: a `finish_block` that moves what the next
/// block's header carries (its time, its producer, what it names as
/// committed), so that tests which finish their blocks build other
/// blocks than tests which do not.
#[test]
fn a_block_the_test_finishes_has_the_header_it_would_have_had() {
    use psibase::*;
    let plain = bare_chain_of_two_producers();
    let finishing = bare_chain_of_two_producers();
    // The first block started with two producers: the one being built.
    let first = head_of(&plain).header.blockNum + 1;
    for _ in 0..4 {
        plain.start_block();
        finishing.finish_block();
        finishing.start_block();
    }
    let head = head_of(&plain);
    assert_eq!(head.header.blockNum, first + 3);
    assert_eq!(head_of(&finishing).blockId, head.blockId);
    for number in 2..=head.header.blockNum {
        let header = plain
            .block_header_bytes(number)
            .expect("a block of the log");
        assert_eq!(
            finishing.block_header_bytes(number),
            Some(header),
            "block {number}"
        );
    }
    // What each names as committed: itself while the chain had one
    // producer (the node's number), and from then on the block before the
    // head it was built on (the tester's).
    for number in 2..=head.header.blockNum {
        let header = plain.block_header(number).unwrap();
        let named = if number < first { number } else { number - 2 };
        assert_eq!(header.commitNum, named, "block {number}");
    }
}

#[test]
fn dump_schema() {
    use psibase::*;
    let s = serde_json::to_string_pretty(&create_schema::<Wrapper>()).unwrap();
    println!("{}", s);
}

#[test]
fn dump_templates() {
    use psibase::*;
    println!("{}", generate_action_templates::<Wrapper>());
}
