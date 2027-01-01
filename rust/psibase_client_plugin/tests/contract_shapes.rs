//! The records that came with contracts 5 and 6, each held to the bytes it
//! packs to, WRITTEN OUT HERE: a member moved, added, taken out or given
//! another type changes the bytes and fails here, where the change has to
//! be made on purpose, because a client and a module built apart read each
//! other by these bytes and by nothing else.
//!
//! How a record packs (pssz), for whoever reads the bytes below: 4 bytes
//! say how long the record's fixed part is; the fixed part holds each
//! member in its order, a number as its bytes (low byte first) and a list
//! or an optional as 4 bytes that say where its content begins, counted
//! from the start of the fixed part; the contents follow in the same
//! order, each ending where the next begins. An optional that is none is
//! an empty content; where a content could itself be empty (text, a list)
//! one byte comes first, 1 for "it is there" and 0 for none. Optionals that
//! are none at the END of a record are left out, and the fixed part is
//! that much shorter: so a record written without a later member, and one
//! written with it none, are the same bytes. A choice of several (an
//! `enum`) is one byte that says which, then that one's content.
//!
//! The last say of a sign-in service and an envelope's `lends` are also in
//! ONE FILE that every side reads (`tests/data/packed-signin-and-lends.json`),
//! with the three mosts of their lists; the test of that file holds the
//! bytes written out here and the crate's constants to it.

use pcp::envelope::Envelope;
use pcp::host::{lent_out_of_bounds, Action, Stored, MAX_ACTIONS, MAX_LENT};
use pcp::signin::{Said, Sending, MAX_PARENT};
use pcp::{account, method, AccountNumber};
use psibase_client_plugin as pcp;
use psio::{PsszPack, PsszUnpack};

mod data_file;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes a line of hex digits stands for; spaces only set its parts
/// apart for the reader.
fn bytes(digits: &str) -> Vec<u8> {
    let digits: String = digits.split_whitespace().collect();
    assert!(digits.len() % 2 == 0, "{digits}");
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).expect("hex"))
        .collect()
}

/// `tokens.transfer`, sent as alice, with three bytes of arguments.
fn transfer() -> Stored {
    Stored {
        service: account!("tokens"),
        method: method!("transfer"),
        data: vec![0, 7, 0],
        sender: account!("alice"),
    }
}

/// `setcode.setCode`, sent as bob, with no arguments at all.
fn set_code() -> Stored {
    Stored {
        service: account!("setcode"),
        method: method!("setCode"),
        data: vec![],
        sender: account!("bob"),
    }
}

/// What a sign-in service is asked about: alice's two actions, sent from
/// the app `shop` in a view of `home`, with no parent.
fn sending() -> Sending {
    Sending {
        id: 0x0102_0304_0506_0708,
        app: account!("shop"),
        origin: account!("home"),
        sender: account!("alice"),
        parent: AccountNumber::new(0),
        actions: vec![transfer(), set_code()],
    }
}

/// What a parent sends instead: two actions of its own service.
fn parents_actions() -> Vec<Action> {
    vec![
        Action {
            method: method!("propose"),
            data: vec![1, 2, 3],
            service: None,
        },
        Action {
            method: method!("approve"),
            data: vec![],
            service: None,
        },
    ]
}

/// An envelope that lends nothing and was never delivered: no origin.
fn plain() -> Envelope {
    Envelope {
        instance: 3,
        request: 9,
        to: "tokens".to_string(),
        method: "pay".to_string(),
        body: vec![0xaa, 0xbb],
        on_behalf_of: Some(4),
        ..Envelope::default()
    }
}

/// THE FORM EVERY DELIVERED ENVELOPE HAS: the broker's `origin` is there
/// and nothing is lent.
fn delivered() -> Envelope {
    Envelope {
        instance: 3,
        request: 12,
        in_reply_to: Some(9),
        from: "tokens".to_string(),
        method: "ok".to_string(),
        body: vec![0xaa, 0xbb],
        origin: Some("shop".to_string()),
        ..Envelope::default()
    }
}

/// [`plain`], lending two accounts.
fn lending() -> Envelope {
    Envelope {
        lends: Some(vec![account!("team"), account!("alice+2")]),
        ..plain()
    }
}

/// THE FAULT THIS CATCHES: a stored action whose members are in another
/// order or of another width than the client's, which would read one
/// account as another (the sender as the service) with nothing to say so.
#[test]
fn a_stored_action_packs_as_its_service_its_method_its_arguments_and_its_sender() {
    let packed = bytes(STORED_TRANSFER);
    assert_eq!(hex(&psio::to_pssz(&transfer())), hex(&packed));
    assert_eq!(psio::from_pssz::<Stored>(&packed).unwrap(), transfer());
    // The four members by where they stand: 28 bytes of fixed part, the
    // service, the method, where the arguments begin, the sender; then
    // the arguments.
    assert_eq!(packed[..4], 28u32.to_le_bytes());
    assert_eq!(packed[4..12], account!("tokens").value.to_le_bytes());
    assert_eq!(packed[12..20], method!("transfer").value.to_le_bytes());
    assert_eq!(packed[20..24], 28u32.to_le_bytes());
    assert_eq!(packed[24..32], account!("alice").value.to_le_bytes());
    assert_eq!(packed[32..], [0, 7, 0]);
    // No arguments: nothing follows the fixed part.
    let packed = bytes(STORED_SET_CODE);
    assert_eq!(hex(&psio::to_pssz(&set_code())), hex(&packed));
    assert_eq!(psio::from_pssz::<Stored>(&packed).unwrap(), set_code());
    assert_eq!(packed.len(), 4 + 28);
}

const STORED_TRANSFER: &str =
    "1c000000 00000000f46aa61f 000000000000e077 1c000000 00000000008f1709 000700";
const STORED_SET_CODE: &str =
    "1c000000 00000000881d5824 00000000008ad36d 1c000000 0000000000c05d5c";

/// THE FAULT THIS CATCHES: the transaction a sign-in service is asked about
/// read with its accounts in another order (the parent as the sender, the
/// origin as the app), or its actions as something else than stored ones.
#[test]
fn what_a_sign_in_service_is_asked_packs_as_five_numbers_and_the_stored_actions() {
    let sending = sending();
    let packed = bytes(SENDING);
    assert_eq!(hex(&psio::to_pssz(&sending)), hex(&packed));
    assert_eq!(psio::from_pssz::<Sending>(&packed).unwrap(), sending);
    // 44 bytes of fixed part: the number, the four accounts in their
    // order, and where the actions begin.
    assert_eq!(packed[..4], 44u32.to_le_bytes());
    assert_eq!(packed[4..12], [8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(packed[12..20], account!("shop").value.to_le_bytes());
    assert_eq!(packed[20..28], account!("home").value.to_le_bytes());
    assert_eq!(packed[28..36], account!("alice").value.to_le_bytes());
    assert_eq!(packed[36..44], [0; 8], "no parent: the sender signs");
    assert_eq!(packed[44..48], 44u32.to_le_bytes());
    // The actions are the stored ones, whole: each is found in the list
    // as the bytes it packs to alone.
    let list = &packed[48..];
    let (first, second) = (bytes(STORED_TRANSFER), bytes(STORED_SET_CODE));
    assert!(list.ends_with(&[first.clone(), second.clone()].concat()));
    assert_eq!(list.len(), 2 * 4 + first.len() + second.len());
    // A parent is the fifth member and nothing else moves.
    let with_parent = Sending {
        parent: account!("team"),
        ..sending.clone()
    };
    let mut expected = packed.clone();
    expected[36..44].copy_from_slice(&account!("team").value.to_le_bytes());
    assert_eq!(hex(&psio::to_pssz(&with_parent)), hex(&expected));
}

const SENDING: &str = "2c000000 0807060504030201 \
     000000000098062a 0000000000182c3c 00000000008f1709 0000000000000000 \
     2c000000 \
     08000000 2b000000 \
     1c000000 00000000f46aa61f 000000000000e077 1c000000 00000000008f1709 000700 \
     1c000000 00000000881d5824 00000000008ad36d 1c000000 0000000000c05d5c";

/// THE FAULT THIS CATCHES: "send it as it is" read as "the parent sends
/// nothing instead", or the other way round: the two answers must not be
/// the same bytes, and neither may read as the other.
#[test]
fn what_a_sign_in_service_says_packs_as_which_answer_and_then_the_parents_actions() {
    let go = bytes(SAID_GO);
    assert_eq!(hex(&psio::to_pssz(&Said::Go)), hex(&go));
    assert_eq!(psio::from_pssz::<Said>(&go).unwrap(), Said::Go);

    let actions = parents_actions();
    let parent = bytes(SAID_PARENT);
    assert_eq!(
        hex(&psio::to_pssz(&Said::Parent(actions.clone()))),
        hex(&parent)
    );
    assert_eq!(
        psio::from_pssz::<Said>(&parent).unwrap(),
        Said::Parent(actions.clone())
    );
    // Which answer it is comes first, in one byte; what follows is the
    // list of actions exactly as `submit` carries one.
    assert_eq!((go[0], parent[0]), (0, 1));
    assert!(parent.ends_with(&psio::to_pssz(&actions)));

    // The parent sending NOTHING instead is not "go".
    let none = psio::to_pssz(&Said::Parent(Vec::new()));
    assert_eq!(hex(&none), hex(&bytes(SAID_PARENT_NOTHING)));
    assert_ne!(none, go);
    assert_eq!(
        psio::from_pssz::<Said>(&none).unwrap(),
        Said::Parent(Vec::new())
    );
    // An answer this crate does not know is refused, not taken for one it
    // knows.
    let mut unknown = go.clone();
    unknown[0] = 2;
    assert!(psio::from_pssz::<Said>(&unknown).is_err());
}

const SAID_GO: &str = "00";
const SAID_PARENT: &str = "01 08000000 1b000000 \
     0c000000 0000000023f6d01a 0c000000 010203 \
     0c000000 00000080670ba701 0c000000";
const SAID_PARENT_NOTHING: &str = "01";

/// THE FAULT THIS CATCHES: a bound taken off a type, or put at another
/// figure than its constant: a list one longer than the bound, unpacked by
/// a host that then holds all of it. And a bound that changed the bytes of
/// a list within it (the written-out bytes above and below are of lists
/// that are).
#[test]
fn a_reader_is_refused_a_list_one_longer_than_its_type_allows() {
    let sending = |count: usize| Sending {
        id: 1,
        app: account!("shop"),
        origin: account!("home"),
        sender: account!("alice"),
        parent: AccountNumber::new(0),
        actions: vec![set_code(); count],
    };
    // A transaction's 64 actions: written (the write that looks) and read.
    let most = sending(MAX_ACTIONS);
    let packed = psio::try_to_pssz(&most).expect("a transaction of the most actions");
    assert_eq!(packed, psio::to_pssz(&most));
    assert_eq!(psio::from_pssz::<Sending>(&packed).unwrap(), most);
    // 65: the plain write packs what it is handed (a WRITER is not held by
    // it), and no reader takes the bytes; the write that looks refuses.
    let over = sending(MAX_ACTIONS + 1);
    let packed = psio::to_pssz(&over);
    let why = psio::from_pssz::<Sending>(&packed)
        .expect_err("one action too many")
        .to_string();
    assert_eq!(why, "pssz: BoundedList overflow");
    assert!(psio::try_to_pssz(&over).is_err());

    // What the parent sends instead: 4 actions, and not 5.
    let action = Action {
        method: method!("approve"),
        data: vec![9],
        service: None,
    };
    let most = Said::Parent(vec![action.clone(); MAX_PARENT]);
    let packed = psio::try_to_pssz(&most).expect("the most actions of a parent");
    assert_eq!(packed, psio::to_pssz(&most));
    assert_eq!(psio::from_pssz::<Said>(&packed).unwrap(), most);
    let over = Said::Parent(vec![action; MAX_PARENT + 1]);
    let packed = psio::to_pssz(&over);
    let why = psio::from_pssz::<Said>(&packed)
        .expect_err("one action too many")
        .to_string();
    assert_eq!(why, "pssz: BoundedList overflow");
    assert!(psio::try_to_pssz(&over).is_err());
    // The bound is the list's and nothing else's: the same five actions
    // are a list `submit` carries.
    let Said::Parent(five) = over else {
        unreachable!()
    };
    assert_eq!(
        psio::from_pssz::<Vec<Action>>(&psio::to_pssz(&five)).unwrap(),
        five
    );
    assert_eq!(packed[1..], psio::to_pssz(&five));

    // What one request lends: 8 accounts, and not 9. An envelope is what
    // every module and every client unpacks first.
    let lending = |count: usize| Envelope {
        instance: 3,
        request: 9,
        to: "tokens".to_string(),
        method: "pay".to_string(),
        lends: Some(
            (1..=count as u64)
                .map(|n| AccountNumber::new(account!("alice").value + n))
                .collect(),
        ),
        ..Envelope::default()
    };
    let most = lending(MAX_LENT);
    assert_eq!(lent_out_of_bounds(most.lends.as_deref().unwrap()), None);
    let packed = psio::try_to_pssz(&most).expect("an envelope that lends the most");
    assert_eq!(packed, psio::to_pssz(&most));
    assert_eq!(psio::from_pssz::<Envelope>(&packed).unwrap(), most);
    let over = lending(MAX_LENT + 1);
    let why = psio::from_pssz::<Envelope>(&psio::to_pssz(&over))
        .expect_err("one account too many")
        .to_string();
    assert_eq!(why, "pssz: BoundedList overflow");
    assert!(psio::try_to_pssz(&over).is_err());
}

/// The envelope as it was before `lends`: its nine members.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
struct EnvelopeBefore {
    instance: u64,
    request: u64,
    in_reply_to: Option<u64>,
    from: String,
    to: String,
    method: String,
    body: Vec<u8>,
    on_behalf_of: Option<u64>,
    origin: Option<String>,
}

/// THE FAULT THIS CATCHES: `lends` anywhere but last, or not optional. An
/// envelope that lends nothing must be the bytes it always was (every
/// message of every module is one), and the lent accounts must be read from
/// the tenth place and from nowhere else.
#[test]
fn an_envelope_that_lends_packs_the_accounts_last_and_one_that_does_not_is_as_before() {
    let plain = plain();
    let before = EnvelopeBefore {
        instance: 3,
        request: 9,
        to: "tokens".to_string(),
        method: "pay".to_string(),
        body: vec![0xaa, 0xbb],
        on_behalf_of: Some(4),
        ..EnvelopeBefore::default()
    };
    assert_eq!(hex(&psio::to_pssz(&plain)), hex(&bytes(ENVELOPE_PLAIN)));
    assert_eq!(psio::to_pssz(&plain), psio::to_pssz(&before));
    assert_eq!(
        psio::from_pssz::<Envelope>(&psio::to_pssz(&before))
            .unwrap()
            .lends,
        None,
        "an envelope written without the member lends nothing"
    );

    // THE FORM EVERY DELIVERED ENVELOPE HAS: the broker's `origin` is
    // there and nothing is lent. It ends with the origin, as it did.
    let delivered = delivered();
    let before = EnvelopeBefore {
        instance: 3,
        request: 12,
        in_reply_to: Some(9),
        from: "tokens".to_string(),
        method: "ok".to_string(),
        body: vec![0xaa, 0xbb],
        origin: Some("shop".to_string()),
        ..EnvelopeBefore::default()
    };
    let packed = bytes(ENVELOPE_DELIVERED);
    assert_eq!(hex(&psio::to_pssz(&delivered)), hex(&packed));
    assert_eq!(psio::to_pssz(&before), packed);
    assert_eq!(psio::from_pssz::<Envelope>(&packed).unwrap(), delivered);
    assert!(packed.ends_with(b"\x01shop"));

    let lending = lending();
    let packed = bytes(ENVELOPE_LENDING);
    assert_eq!(hex(&psio::to_pssz(&lending)), hex(&packed));
    assert_eq!(psio::from_pssz::<Envelope>(&packed).unwrap(), lending);
    // The accounts are the last 16 bytes: two numbers, in the order given.
    let (team, numbered) = (account!("team"), account!("alice+2"));
    assert_eq!(
        packed[packed.len() - 16..],
        [team.value.to_le_bytes(), numbered.value.to_le_bytes()].concat()
    );
    // A list that is there and empty is not "no list": the two are told
    // apart on the wire, so that the first can be refused.
    let empty = Envelope {
        lends: Some(Vec::new()),
        ..plain.clone()
    };
    assert_ne!(psio::to_pssz(&empty), psio::to_pssz(&plain));
    assert_eq!(
        psio::from_pssz::<Envelope>(&psio::to_pssz(&empty))
            .unwrap()
            .lends,
        Some(Vec::new())
    );
}

const ENVELOPE_PLAIN: &str = "28000000 0300000000000000 0900000000000000 \
     28000000 28000000 28000000 2e000000 31000000 33000000 \
     746f6b656e73 706179 aabb 0400000000000000";
/// Nine members written; the tenth (`lends`) is none and left out. 44 bytes
/// of fixed part, the two numbers and seven places; then the request answered, who
/// answers, the method, the body, and the origin behind the byte that says
/// it is there. (`to` and `on_behalf_of` are empty: nothing where they
/// would be.)
const ENVELOPE_DELIVERED: &str = "2c000000 0300000000000000 0c00000000000000 \
     2c000000 34000000 3a000000 3a000000 3c000000 3e000000 3e000000 \
     0900000000000000 746f6b656e73 6f6b aabb 01 73686f70";
const ENVELOPE_LENDING: &str = "30000000 0300000000000000 0900000000000000 \
     30000000 30000000 30000000 36000000 39000000 3b000000 \
     43000000 44000000 \
     746f6b656e73 706179 aabb 0400000000000000 00 \
     01 000000000012161e 02000000008f1709";

/// THE FAULT THIS CATCHES: a bound that is off by one, or a list taken that
/// says nothing (empty), names no account (0) or names one twice.
#[test]
fn a_request_lends_one_to_eight_different_accounts() {
    let numbered = |n: u64| AccountNumber::new(account!("alice").value + n);
    let list = |count: usize| (0..count as u64).map(numbered).collect::<Vec<_>>();

    assert_eq!(lent_out_of_bounds(&list(1)), None);
    assert_eq!(lent_out_of_bounds(&list(MAX_LENT)), None);
    let many = lent_out_of_bounds(&list(MAX_LENT + 1)).expect("one too many");
    assert!(many.contains(&format!("at most {MAX_LENT} ")), "{many}");

    let empty = lent_out_of_bounds(&[]).expect("an empty list");
    assert!(empty.contains("at least one"), "{empty}");

    let zero = lent_out_of_bounds(&[numbered(0), AccountNumber::new(0)]).expect("a zero");
    assert!(zero.contains("0 is no account"), "{zero}");

    // Twice, at the two ends of a full list: found wherever it stands.
    let mut twice = list(MAX_LENT);
    twice[MAX_LENT - 1] = twice[0];
    let said = lent_out_of_bounds(&twice).expect("one account twice");
    assert!(said.contains("twice"), "{said}");
    // Each refusal is its own sentence.
    let all = [many, empty, zero, said];
    for (at, one) in all.iter().enumerate() {
        assert!(!all[..at].contains(one), "{one}");
    }
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn number(n: u64) -> String {
    quoted(&n.to_string())
}

fn or_null(member: Option<String>) -> String {
    member.unwrap_or("null".to_string())
}

fn stored_in_the_file(stored: &Stored) -> String {
    format!(
        "{{\"service\": {}, \"serviceText\": {}, \"method\": {}, \"methodText\": {}, \"data\": {}, \"sender\": {}, \"senderText\": {}}}",
        number(stored.service.value),
        quoted(&stored.service.text()),
        number(stored.method.value),
        quoted(&stored.method.to_string()),
        quoted(&hex(&stored.data)),
        number(stored.sender.value),
        quoted(&stored.sender.text())
    )
}

fn action_in_the_file(action: &Action) -> String {
    format!(
        "{{\"method\": {}, \"methodText\": {}, \"data\": {}, \"service\": {}}}",
        number(action.method.value),
        quoted(&action.method.to_string()),
        quoted(&hex(&action.data)),
        or_null(action.service.map(|service| number(service.value)))
    )
}

/// The three answers of the file, each with its bytes as written out above.
fn said() -> [(&'static str, Said, &'static str); 3] {
    [
        ("go", Said::Go, SAID_GO),
        (
            "parent-two-actions",
            Said::Parent(parents_actions()),
            SAID_PARENT,
        ),
        (
            "parent-nothing",
            Said::Parent(Vec::new()),
            SAID_PARENT_NOTHING,
        ),
    ]
}

/// The three envelopes of the file, each with its bytes as written out
/// above.
fn envelopes() -> [(&'static str, Envelope, &'static str); 3] {
    [
        ("plain", plain(), ENVELOPE_PLAIN),
        ("delivered", delivered(), ENVELOPE_DELIVERED),
        ("lending", lending(), ENVELOPE_LENDING),
    ]
}

const ABOUT: &str = "The packed forms of the last say a sign-in service has over a transaction (psibase_client_plugin::signin::Sending, Said) and of an envelope that lends accounts (psibase_client_plugin::envelope::Envelope, its last member lends). Every number is decimal digits in a string; every byte string is lower-case hex; a text member of an envelope is the text; null is none; a member that ends in Text is for a person reading this file and decides nothing. bounds: the most actions of one transaction (maxActions: the list a service is asked about), the most actions a parent sends instead (maxParent), the most accounts one request lends (maxLent); each is held on its type, so a reader refuses a list one longer. sending: what the service is asked; parent 0 is no parent. said: its answers; go is send it as it is, parent is the parent sends these actions instead, and a parent that sends none is not go. envelopes: plain lends nothing and has no origin; delivered is the form every delivered envelope has (an origin, nothing lent: the bytes it was before the member lends); lending is plain with two accounts lent.";

/// The whole file, as this crate's cases and constants make it.
fn file() -> String {
    let mut out = String::from("{\n");
    out += &format!(" \"about\": {},\n", quoted(ABOUT));
    out += &format!(
        " \"bounds\": {{\"maxActions\": {}, \"maxParent\": {}, \"maxLent\": {}}},\n",
        number(MAX_ACTIONS as u64),
        number(MAX_PARENT as u64),
        number(MAX_LENT as u64)
    );
    let asked = sending();
    let actions: Vec<String> = asked.actions.iter().map(stored_in_the_file).collect();
    out += &format!(
        " \"sending\": {{\"id\": {}, \"app\": {}, \"appText\": {}, \"origin\": {}, \"originText\": {}, \"sender\": {}, \"senderText\": {}, \"parent\": {}, \"parentText\": {}, \"actions\": [\n   {}\n  ], \"packed\": {}}},\n",
        number(asked.id),
        number(asked.app.value),
        quoted(&asked.app.text()),
        number(asked.origin.value),
        quoted(&asked.origin.text()),
        number(asked.sender.value),
        quoted(&asked.sender.text()),
        number(asked.parent.value),
        quoted(&asked.parent.text()),
        actions.join(",\n   "),
        quoted(&hex(&psio::to_pssz(&asked)))
    );
    out += " \"said\": [\n";
    let rows: Vec<String> = said()
        .iter()
        .map(|(name, said, _)| {
            let (which, actions) = match said {
                Said::Go => ("go", None),
                Said::Parent(actions) => ("parent", Some(actions)),
            };
            let actions = actions.map(|actions| {
                let each: Vec<String> = actions.iter().map(action_in_the_file).collect();
                format!("[{}]", each.join(", "))
            });
            format!(
                "  {{\"name\": {}, \"which\": {}, \"actions\": {}, \"packed\": {}}}",
                quoted(name),
                quoted(which),
                or_null(actions),
                quoted(&hex(&psio::to_pssz(said)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"envelopes\": [\n";
    let rows: Vec<String> = envelopes()
        .iter()
        .map(|(name, envelope, _)| {
            let lends = envelope.lends.as_ref().map(|lent| {
                let each: Vec<String> = lent.iter().map(|one| number(one.value)).collect();
                format!("[{}]", each.join(", "))
            });
            let lends_text = envelope.lends.as_ref().map(|lent| {
                let each: Vec<String> = lent.iter().map(|one| quoted(&one.text())).collect();
                format!("[{}]", each.join(", "))
            });
            format!(
                "  {{\"name\": {}, \"instance\": {}, \"request\": {}, \"inReplyTo\": {}, \"from\": {}, \"to\": {}, \"method\": {}, \"body\": {}, \"onBehalfOf\": {}, \"origin\": {}, \"lends\": {}, \"lendsText\": {}, \"packed\": {}}}",
                quoted(name),
                number(envelope.instance),
                number(envelope.request),
                or_null(envelope.in_reply_to.map(number)),
                quoted(&envelope.from),
                quoted(&envelope.to),
                quoted(&envelope.method),
                quoted(&hex(&envelope.body)),
                or_null(envelope.on_behalf_of.map(number)),
                or_null(envelope.origin.as_deref().map(quoted)),
                or_null(lends),
                or_null(lends_text),
                quoted(&hex(&psio::to_pssz(envelope)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ]\n}\n";
    out
}

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/packed-signin-and-lends.json"
);

/// THE FILE IS WHAT THIS CRATE PACKS, AND ITS THREE MOSTS: a change to a
/// member of `Sending`, `Said` or `Envelope`, to the bytes written out
/// above, or to `MAX_ACTIONS`, `MAX_PARENT` or `MAX_LENT` changes the
/// file's text and fails here until the file is written again on purpose;
/// every other side's test then reads the new bytes and the new figures.
///
/// The file's packed forms are the bytes written out in this file, each
/// compared here; and each most is the one its type refuses a list over
/// (`a_reader_is_refused_a_list_one_longer_than_its_type_allows`).
#[test]
fn the_last_say_and_lends_vectors_every_side_reads_are_these_bytes() {
    assert_eq!(hex(&psio::to_pssz(&sending())), hex(&bytes(SENDING)));
    for (name, said, written_out) in said() {
        assert_eq!(
            hex(&psio::to_pssz(&said)),
            hex(&bytes(written_out)),
            "{name}"
        );
    }
    for (name, envelope, written_out) in envelopes() {
        assert_eq!(
            hex(&psio::to_pssz(&envelope)),
            hex(&bytes(written_out)),
            "{name}"
        );
    }
    let now = file();
    for written_out in [
        SENDING,
        SAID_GO,
        SAID_PARENT,
        SAID_PARENT_NOTHING,
        ENVELOPE_PLAIN,
        ENVELOPE_DELIVERED,
        ENVELOPE_LENDING,
    ] {
        let packed = format!("\"packed\": \"{}\"", hex(&bytes(written_out)));
        assert!(now.contains(&packed), "{written_out}");
    }
    data_file::held_to(PATH, &now);
}
