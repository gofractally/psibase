//! The token of an invite link, and what this device keeps about invites
//! (src/token.rs), with a played device in the plugin's place: a decoder, an
//! opener, a check of keys, a node and the four buckets.
//!
//! THE FAULT, in each: a link's text, what the invite it names holds, and a
//! kept record that does not read, each stopped the plugin on an `unwrap`;
//! and an opened secret was kept under the invite's id alone, so that the
//! next link with that id was taken with any key. Held here: a link that
//! does not read or does not open its invite is the export's error; a call
//! that is refused has written nothing; a kept record that cannot be read is
//! no record, and the call that found it deletes it.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};

use crate::token::{
    self, CurrentDetails, Device, DeviceDetails, FixedDetails, Kept, Refused, Sealed,
};

const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A played decoder, as strict as the Base64 plugin's: the alphabet alone,
/// groups of four, the padding at the end only and all of it, no bit left
/// over.
fn decode(alphabet: &[u8; 64], text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    let padding = text.iter().rev().take_while(|&&c| c == b'=').count();
    if text.len() % 4 != 0 || padding > 2 {
        return None;
    }
    let (mut bits, mut held, mut bytes) = (0u32, 0, Vec::new());
    for c in &text[..text.len() - padding] {
        bits = (bits << 6) | alphabet.iter().position(|a| a == c)? as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    (bits == 0).then_some(bytes)
}

fn encode(alphabet: &[u8; 64], bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0u32, |bits, &b| (bits << 8) | b as u32);
        let bits = bits << (8 * (3 - group.len()));
        for digit in 0..4 {
            text.push(if digit <= group.len() {
                alphabet[((bits >> (18 - 6 * digit)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    text
}

/// How a call ended that did not go through: a request that failed, in its
/// words, or what was refused.
#[derive(Debug, Clone, PartialEq)]
enum Stopped {
    Failed(&'static str),
    Refused(Refused),
}

impl From<Refused> for Stopped {
    fn from(refused: Refused) -> Self {
        Stopped::Refused(refused)
    }
}

/// What the node holds of an invite.
struct Invite {
    secret: String,
    ends: &'static str,
    left: u16,
}

/// A played device: who calls, what the node holds, what the device keeps;
/// and what was asked of the node and written to the device, in order.
struct Played {
    sender: &'static str,
    active: &'static str,
    node: BTreeMap<u32, Invite>,
    /// The node does not answer: the words the request fails with.
    down: Option<&'static str>,
    kept: BTreeMap<(&'static str, String), Vec<u8>>,
    asked: Vec<String>,
    written: Vec<String>,
}

impl Device for Played {
    type Failed = Stopped;

    fn sender(&self) -> String {
        self.sender.to_string()
    }

    fn active_app(&self) -> String {
        self.active.to_string()
    }

    fn now(&self) -> DateTime<Utc> {
        date(NOW)
    }

    fn decode_url(&self, text: &str) -> Option<Vec<u8>> {
        decode(URL, text)
    }

    fn decode_standard(&self, text: &str) -> Option<Vec<u8>> {
        decode(STANDARD, text)
    }

    // (The played seal: the key, and then what is sealed.)
    fn open(&self, key: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        sealed.strip_prefix(key).map(<[u8]>::to_vec)
    }

    // (The played rule: a private key says that it is one.)
    fn is_key(&self, text: &str) -> bool {
        text.starts_with("a private key")
    }

    fn read_sealed(&mut self, invite_id: u32) -> Result<Option<Sealed>, Stopped> {
        self.asked.push(format!("the secret of {invite_id}"));
        if let Some(why) = self.down {
            return Err(Stopped::Failed(why));
        }
        Ok(self.node.get(&invite_id).map(|invite| Sealed {
            secret: invite.secret.clone(),
            expiry_date: invite.ends.to_string(),
        }))
    }

    fn read_left(&mut self, invite_id: u32) -> Result<Option<u16>, Stopped> {
        self.asked.push(format!("what is left of {invite_id}"));
        if let Some(why) = self.down {
            return Err(Stopped::Failed(why));
        }
        Ok(self.node.get(&invite_id).map(|invite| invite.left))
    }

    fn get(&self, kept: Kept, name: &str) -> Option<Vec<u8>> {
        self.kept.get(&(kept.bucket(), name.to_string())).cloned()
    }

    fn set(&mut self, kept: Kept, name: &str, value: &[u8]) {
        self.written.push(format!("set {}/{name}", kept.bucket()));
        self.kept
            .insert((kept.bucket(), name.to_string()), value.to_vec());
    }

    fn delete(&mut self, kept: Kept, name: &str) {
        self.written
            .push(format!("delete {}/{name}", kept.bucket()));
        self.kept.remove(&(kept.bucket(), name.to_string()));
    }
}

const KEY: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const OTHER_KEY: [u8; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];

/// The link of invite 7 with `KEY`, as the plugin writes it: the id's four
/// bytes with the low one first, the key's sixteen, and the final `=`.
const LINK: &str = "BwAAAAECAwQFBgcICQoLDA0ODxA=";

const NOW: &str = "2026-03-01T12:00:00Z";
const LATER: &str = "2026-03-02T12:00:00Z";
const EARLIER: &str = "2026-02-28T12:00:00Z";

const PRIVATE_KEY: &str = "a private key: the one of invite 7";
const DOWN: &str = "Graphql error: the node answered 503: the node is starting";
/// Bytes that are no kept record of any shape, and no text.
const UNREADABLE: &[u8] = b"\xff";

// What the played device was asked, and what was written to it.
const ASK_SECRET: &str = "the secret of 7";
const ASK_LEFT: &str = "what is left of 7";
const KEEP_OPENED: &str = "set fixed/BwAAAAECAwQFBgcICQoLDA0ODxA=";
const DROP_OPENED: &str = "delete fixed/BwAAAAECAwQFBgcICQoLDA0ODxA=";
const KEEP_TOKEN: &str = "set invites/app-a";
const DROP_TOKEN: &str = "delete invites/app-a";
const KEEP_NOTED: &str = "set device-memory/7";
const DROP_NOTED: &str = "delete device-memory/7";
const KEEP_LEFT: &str = "set current/7";

fn date(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

fn link(id: u32, key: &[u8; 16]) -> String {
    encode(URL, &[id.to_le_bytes().as_slice(), key.as_slice()].concat())
}

/// `plain` sealed with `key`, as the node holds it.
fn sealed(key: &[u8; 16], plain: &[u8]) -> String {
    encode(STANDARD, &[key.as_slice(), plain].concat())
}

fn noted(account_created: bool, accepted: bool, rejected: bool) -> Vec<u8> {
    psio::to_pssz(&DeviceDetails {
        account_created,
        accepted,
        rejected,
    })
}

fn opened(expiry_date: &str, private_key: &str) -> Vec<u8> {
    psio::to_pssz(&FixedDetails {
        expiry_date: expiry_date.to_string(),
        private_key: private_key.to_string(),
    })
}

/// Invite 7 is at the node: its secret opens with `KEY` to a private key, it
/// ends later and one account can be made with it. Application `app-a` calls
/// and is active. The device keeps nothing.
fn device() -> Played {
    let invite = Invite {
        secret: sealed(&KEY, PRIVATE_KEY.as_bytes()),
        ends: LATER,
        left: 1,
    };
    Played {
        sender: "app-a",
        active: "app-a",
        node: BTreeMap::from([(7, invite)]),
        down: None,
        kept: BTreeMap::new(),
        asked: Vec::new(),
        written: Vec::new(),
    }
}

/// And `app-a` has the link of invite 7 in hand.
fn in_hand() -> Played {
    device().keeping(Kept::Tokens, "app-a", LINK.as_bytes())
}

/// And what else a device keeps, which no call about `app-a` and invite 7
/// has any business with: another application's token and what was noted of
/// another invite.
fn among_others(played: Played) -> Played {
    played
        .keeping(Kept::Tokens, "app-b", link(8, &OTHER_KEY).as_bytes())
        .keeping(Kept::Noted, "8", &noted(true, true, false))
}

impl Played {
    fn keeping(mut self, kept: Kept, name: &str, value: &[u8]) -> Self {
        self.kept
            .insert((kept.bucket(), name.to_string()), value.to_vec());
        self
    }

    fn with_invite(mut self, change: impl FnOnce(&mut Invite)) -> Self {
        change(self.node.get_mut(&7).unwrap());
        self
    }

    fn without_invite(mut self) -> Self {
        self.node.clear();
        self
    }

    fn down(mut self) -> Self {
        self.down = Some(DOWN);
        self
    }

    /// The text of the token `app` has in hand.
    fn token_of(&self, app: &str) -> Option<String> {
        let kept = self.get(Kept::Tokens, app)?;
        Some(String::from_utf8_lossy(&kept).to_string())
    }

    /// What is kept of the opened secret of `LINK`: when the invite ends, and
    /// the private key.
    fn opened(&self) -> Option<(String, String)> {
        let kept = psio::from_pssz::<FixedDetails>(&self.get(Kept::Opened, LINK)?).ok()?;
        Some((kept.expiry_date, kept.private_key))
    }

    /// What is noted of invite 7: an account was made, it was accepted, it
    /// was rejected.
    fn noted(&self) -> Option<(bool, bool, bool)> {
        let kept = psio::from_pssz::<DeviceDetails>(&self.get(Kept::Noted, "7")?).ok()?;
        Some((kept.account_created, kept.accepted, kept.rejected))
    }
}

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

fn refused<T>(why: Refused) -> Result<T, Stopped> {
    Err(Stopped::Refused(why))
}

fn failed<T>() -> Result<T, Stopped> {
    Err(Stopped::Failed(DOWN))
}

/// What a call answered, what it asked of the node, what it wrote.
type Outcome<T> = (Result<T, Stopped>, Vec<String>, Vec<String>);

fn outcome<T>(mut played: Played, call: fn(&mut Played) -> Result<T, Stopped>) -> Outcome<T> {
    let answer = call(&mut played);
    (answer, played.asked, played.written)
}

fn import(played: &mut Played) -> Result<Option<u32>, Stopped> {
    token::import(played, LINK)
}

// ---------------------------------------------------------------------------
// THE TOKEN: what a link's text reads as.

/// The invite's id, the key, and the form the token is kept in.
type Read = Result<(u32, Vec<u8>, String), Refused>;

fn read(text: &str) -> Read {
    token::token_of(&device(), text).map(|token| (token.invite_id, token.key, token.text))
}

fn not_read() -> Read {
    Err(Refused::TokenNotRead)
}

#[test]
fn a_link_with_its_final_padding_and_one_whose_padding_was_cut_off_are_the_same_token() {
    let token: Read = Ok((7, KEY.to_vec(), LINK.to_string()));
    assert_eq!(
        [read(LINK), read("BwAAAAECAwQFBgcICQoLDA0ODxA")],
        [token.clone(), token]
    );
}

#[test]
fn a_tokens_first_four_bytes_are_the_invites_id_low_byte_first_and_the_rest_is_its_key() {
    let text = encode(
        URL,
        &[[4u8, 3, 2, 1].as_slice(), OTHER_KEY.as_slice()].concat(),
    );
    assert_eq!(
        read(&text),
        Ok((0x0102_0304, OTHER_KEY.to_vec(), text.clone()))
    );
}

#[test]
fn a_link_one_character_short_is_not_read() {
    assert_eq!(
        [
            read("BwAAAAECAwQFBgcICQoLDA0ODx="),
            read("BwAAAAECAwQFBgcICQoLDA0ODx")
        ],
        [not_read(), not_read()]
    );
}

#[test]
fn a_link_one_character_long_is_not_read() {
    assert_eq!(
        [
            read("BwAAAAECAwQFBgcICQoLDA0ODxAA="),
            read("BwAAAAECAwQFBgcICQoLDA0ODxAA")
        ],
        [not_read(), not_read()]
    );
}

#[test]
fn a_link_with_a_padding_in_its_middle_is_not_read() {
    assert_eq!(
        [
            read("BwAAAAECAwQF=gcICQoLDA0ODxA="),
            read("BwAAAAECAwQF=gcICQoLDA0ODxA")
        ],
        [not_read(), not_read()]
    );
}

#[test]
fn a_link_with_two_paddings_at_its_end_is_not_read() {
    assert_eq!(read("BwAAAAECAwQFBgcICQoLDA0ODxA=="), not_read());
}

#[test]
fn text_that_is_no_base64url_is_not_read() {
    assert_eq!(
        [
            // (`+` is base64's, and not base64url's.)
            read("BwAAAAECAwQFBgcICQoLDA0ODx+="),
            read("an invite, as somebody typed it"),
            read("")
        ],
        [not_read(), not_read(), not_read()]
    );
}

#[test]
fn text_that_decodes_to_another_length_than_a_tokens_is_not_read() {
    // (Seventeen and twenty-three bytes end in one `=`, as a token does;
    // nineteen end in two.)
    let of = |length: usize| read(&encode(URL, &vec![9; length]));
    assert_eq!(
        [of(17), of(23), of(19)],
        [not_read(), not_read(), not_read()]
    );
}

// ---------------------------------------------------------------------------
// A LINK IS TAKEN IN (`import-invite-token`).

#[test]
fn a_good_link_is_opened_at_the_node_kept_and_only_then_put_in_the_applications_hand() {
    assert_eq!(
        outcome(device(), import),
        (
            Ok(Some(7)),
            lines(&[ASK_SECRET]),
            lines(&[KEEP_OPENED, KEEP_TOKEN])
        )
    );
}

#[test]
fn a_link_is_kept_in_one_form_whichever_form_it_came_in() {
    let mut played = device();
    let _ = token::import(&mut played, "BwAAAAECAwQFBgcICQoLDA0ODxA");
    assert_eq!(
        (played.written.clone(), played.token_of("app-a")),
        (lines(&[KEEP_OPENED, KEEP_TOKEN]), Some(LINK.to_string()))
    );
}

#[test]
fn what_is_kept_of_an_opened_secret_is_when_the_invite_ends_and_the_private_key() {
    let mut played = device();
    let _ = import(&mut played);
    assert_eq!(
        played.opened(),
        Some((LATER.to_string(), PRIVATE_KEY.to_string()))
    );
}

#[test]
fn a_link_is_taken_in_for_the_application_that_called_and_read_for_the_one_that_is_active() {
    let mut played = Played {
        sender: "app-b",
        ..device()
    };
    let imported = import(&mut played);
    let active = token::active_id(&mut played);
    assert_eq!(
        (imported, active, played.token_of("app-b")),
        (Ok(Some(7)), Ok(None), Some(LINK.to_string()))
    );
}

#[test]
fn a_link_whose_key_does_not_open_its_invites_secret_is_refused_and_nothing_is_written() {
    let mut played = device();
    let answer = token::import(&mut played, &link(7, &OTHER_KEY));
    assert_eq!(
        (answer, played.asked, played.written),
        (
            refused(Refused::TokenDoesNotOpen),
            lines(&[ASK_SECRET]),
            lines(&[])
        )
    );
}

#[test]
fn an_invite_whose_secret_is_no_base64_is_refused_and_nothing_is_written() {
    let played = device().with_invite(|invite| invite.secret = "no base64!".to_string());
    assert_eq!(
        outcome(played, import),
        (
            refused(Refused::TokenDoesNotOpen),
            lines(&[ASK_SECRET]),
            lines(&[])
        )
    );
}

#[test]
fn an_invite_whose_secret_opens_to_what_is_no_text_is_refused_and_nothing_is_written() {
    let played =
        device().with_invite(|invite| invite.secret = sealed(&KEY, b"a private key \xff\xfe"));
    assert_eq!(
        outcome(played, import),
        (
            refused(Refused::TokenDoesNotOpen),
            lines(&[ASK_SECRET]),
            lines(&[])
        )
    );
}

#[test]
fn an_invite_whose_secret_opens_to_text_that_is_no_key_is_refused_and_nothing_is_written() {
    let played =
        device().with_invite(|invite| invite.secret = sealed(&KEY, b"a greeting, and no key"));
    assert_eq!(
        outcome(played, import),
        (
            refused(Refused::TokenDoesNotOpen),
            lines(&[ASK_SECRET]),
            lines(&[])
        )
    );
}

#[test]
fn an_invite_whose_end_is_no_date_is_an_answer_that_cannot_be_read_and_nothing_is_written() {
    let played = device().with_invite(|invite| invite.ends = "next week");
    let why = "the answer to the invite's query cannot be read: its `expiryDate` is no date";
    assert_eq!(
        outcome(played, import),
        (
            refused(Refused::InviteNotRead(why.to_string())),
            lines(&[ASK_SECRET]),
            lines(&[])
        )
    );
}

#[test]
fn a_read_of_the_invite_that_failed_is_that_failure_and_nothing_is_written() {
    assert_eq!(
        outcome(device().down(), import),
        (failed(), lines(&[ASK_SECRET]), lines(&[]))
    );
}

#[test]
fn a_link_to_an_invite_that_is_gone_is_not_taken_in_and_nothing_is_kept_of_it() {
    assert_eq!(
        outcome(device().without_invite(), import),
        (Ok(None), lines(&[ASK_SECRET]), lines(&[DROP_OPENED]))
    );
}

#[test]
fn a_link_to_an_invite_that_is_over_is_not_taken_in_and_nothing_is_kept_of_it() {
    let over = |ends: &'static str| {
        let played = device().with_invite(|invite| invite.ends = ends);
        outcome(played, import)
    };
    let not_taken: Outcome<Option<u32>> = (
        Ok(None),
        lines(&[ASK_SECRET]),
        lines(&[KEEP_OPENED, DROP_OPENED]),
    );
    // (An invite ends AT its end: at that moment it is over.)
    assert_eq!([over(EARLIER), over(NOW)], [not_taken.clone(), not_taken]);
}

#[test]
fn a_link_to_an_invite_that_was_accepted_here_is_not_taken_in_and_the_node_is_not_asked() {
    let played = device().keeping(Kept::Noted, "7", &noted(false, true, false));
    assert_eq!(
        outcome(played, import),
        (Ok(None), lines(&[]), lines(&[DROP_OPENED]))
    );
}

#[test]
fn a_link_to_an_invite_that_was_rejected_here_is_not_taken_in_and_the_node_is_not_asked() {
    let played = device().keeping(Kept::Noted, "7", &noted(false, false, true));
    assert_eq!(
        outcome(played, import),
        (Ok(None), lines(&[]), lines(&[DROP_OPENED]))
    );
}

#[test]
fn a_link_to_an_invite_that_an_account_was_made_with_here_is_still_taken_in() {
    let played = device().keeping(Kept::Noted, "7", &noted(true, false, false));
    assert_eq!(
        outcome(played, import),
        (
            Ok(Some(7)),
            lines(&[ASK_SECRET]),
            lines(&[KEEP_OPENED, KEEP_TOKEN])
        )
    );
}

/// THE FAULT: an opened secret kept under the invite's id alone. While a good
/// link's secret was kept, a link with that id and ANY key was "valid": its
/// key was never tried, and its token took the good one's place in the
/// application's hand.
#[test]
fn a_link_with_a_known_invites_id_and_another_key_is_tried_against_the_secret_and_refused() {
    let mut played = device();
    let _ = import(&mut played);
    let answer = token::import(&mut played, &link(7, &OTHER_KEY));
    assert_eq!(
        (
            answer,
            played.asked.clone(),
            played.written.clone(),
            played.token_of("app-a")
        ),
        (
            refused(Refused::TokenDoesNotOpen),
            lines(&[ASK_SECRET, ASK_SECRET]),
            lines(&[KEEP_OPENED, KEEP_TOKEN]),
            Some(LINK.to_string())
        )
    );
}

#[test]
fn a_token_whose_secret_is_kept_is_not_opened_at_the_node_again() {
    let mut played = device();
    let first = import(&mut played);
    let again = import(&mut played);
    assert_eq!(
        (first, again, played.asked),
        (Ok(Some(7)), Ok(Some(7)), lines(&[ASK_SECRET]))
    );
}

#[test]
fn an_invite_that_is_over_by_what_is_kept_of_it_is_over() {
    let played = device().keeping(Kept::Opened, LINK, &opened(EARLIER, PRIVATE_KEY));
    assert_eq!(
        outcome(played, import),
        (Ok(None), lines(&[]), lines(&[DROP_OPENED]))
    );
}

#[test]
fn a_kept_secret_that_cannot_be_read_is_read_again_from_the_node_and_written_over() {
    let mut played = device().keeping(Kept::Opened, LINK, UNREADABLE);
    let answer = import(&mut played);
    assert_eq!(
        (
            answer,
            played.asked.clone(),
            played.written.clone(),
            played.opened()
        ),
        (
            Ok(Some(7)),
            lines(&[ASK_SECRET]),
            lines(&[KEEP_OPENED, KEEP_TOKEN]),
            Some((LATER.to_string(), PRIVATE_KEY.to_string()))
        )
    );
}

#[test]
fn a_kept_secret_whose_end_is_no_date_is_read_again_from_the_node_and_written_over() {
    let mut played = device().keeping(Kept::Opened, LINK, &opened("next week", PRIVATE_KEY));
    let answer = import(&mut played);
    assert_eq!(
        (
            answer,
            played.asked.clone(),
            played.written.clone(),
            played.opened()
        ),
        (
            Ok(Some(7)),
            lines(&[ASK_SECRET]),
            lines(&[KEEP_OPENED, KEEP_TOKEN]),
            Some((LATER.to_string(), PRIVATE_KEY.to_string()))
        )
    );
}

// ---------------------------------------------------------------------------
// EVERY EXPORT, on one device: what it answers and what it writes there.

type Each = Vec<(&'static str, String, Vec<String>)>;

fn each_call(device: fn() -> Played) -> Each {
    fn one<T: std::fmt::Debug>(
        name: &'static str,
        mut played: Played,
        call: fn(&mut Played) -> Result<T, Stopped>,
    ) -> (&'static str, String, Vec<String>) {
        let answer = call(&mut played);
        (name, format!("{answer:?}"), played.written)
    }
    vec![
        one("the link is taken in", device(), import),
        one("the active invite", device(), token::active_id),
        one("can it create an account", device(), token::can_create),
        one("an account is noted", device(), token::note_created),
        one("the acceptance is noted", device(), token::note_accepted),
        one("the credential's key", device(), token::credential_key),
        one("it is rejected", device(), token::reject_active),
    ]
}

fn each(expected: &[(&'static str, &str, &[&str])]) -> Each {
    expected
        .iter()
        .map(|(name, answer, written)| (*name, answer.to_string(), lines(written)))
        .collect()
}

#[test]
fn with_a_link_in_hand_each_export_answers_about_its_invite() {
    assert_eq!(
        each_call(|| among_others(in_hand())),
        each(&[
            (
                "the link is taken in",
                "Ok(Some(7))",
                &[KEEP_OPENED, KEEP_TOKEN]
            ),
            ("the active invite", "Ok(Some(7))", &[KEEP_OPENED]),
            (
                "can it create an account",
                "Ok(true)",
                &[KEEP_OPENED, KEEP_LEFT]
            ),
            ("an account is noted", "Ok(())", &[KEEP_OPENED, KEEP_NOTED]),
            (
                "the acceptance is noted",
                "Ok(())",
                &[KEEP_OPENED, KEEP_NOTED]
            ),
            (
                "the credential's key",
                r#"Ok("a private key: the one of invite 7")"#,
                &[KEEP_OPENED]
            ),
            (
                "it is rejected",
                "Ok(())",
                &[KEEP_OPENED, DROP_OPENED, KEEP_NOTED]
            ),
        ])
    );
}

/// What each export answers where the application has NO token in hand, and
/// what a call must have written by then.
fn with_no_token(written: &[&str]) -> Each {
    each(&[
        (
            "the link is taken in",
            "Ok(Some(7))",
            &[KEEP_OPENED, KEEP_TOKEN],
        ),
        ("the active invite", "Ok(None)", written),
        ("can it create an account", "Ok(false)", written),
        (
            "an account is noted",
            "Err(Refused(NoActiveInvite))",
            written,
        ),
        (
            "the acceptance is noted",
            "Err(Refused(NoActiveInvite))",
            written,
        ),
        (
            "the credential's key",
            "Err(Refused(NoActiveInvite))",
            written,
        ),
        ("it is rejected", "Ok(())", written),
    ])
}

#[test]
fn with_no_link_in_hand_each_export_says_so_and_writes_nothing() {
    assert_eq!(each_call(|| among_others(device())), with_no_token(&[]));
}

/// THE FAULT: a kept token that is no text stopped the plugin, in every
/// export that reads it, for as long as the session lasted. It is no token;
/// the call that found it deletes it (with that call's other writes), and
/// touches nothing else the device keeps. The link, opened again, is taken
/// in as any other.
#[test]
fn a_kept_token_that_is_no_text_is_no_token_and_the_call_that_found_it_deletes_it() {
    assert_eq!(
        each_call(|| among_others(device().keeping(Kept::Tokens, "app-a", b"\xff\xfe"))),
        with_no_token(&[DROP_TOKEN])
    );
}

#[test]
fn a_kept_token_that_is_text_and_no_token_is_no_token_and_the_call_that_found_it_deletes_it() {
    assert_eq!(
        each_call(|| among_others(device().keeping(Kept::Tokens, "app-a", b"not a token"))),
        with_no_token(&[DROP_TOKEN])
    );
}

/// THE FAULT: what the device noted of an invite, where it does not read,
/// stopped the plugin in every export, for that invite and for good. It is
/// no record: each export answers as with nothing noted, and the call that
/// found it deletes it and touches nothing else the device keeps.
#[test]
fn what_was_noted_of_an_invite_that_cannot_be_read_is_no_record_and_the_call_that_found_it_deletes_it(
) {
    assert_eq!(
        each_call(|| among_others(in_hand().keeping(Kept::Noted, "7", UNREADABLE))),
        each(&[
            (
                "the link is taken in",
                "Ok(Some(7))",
                &[DROP_NOTED, KEEP_OPENED, KEEP_TOKEN]
            ),
            (
                "the active invite",
                "Ok(Some(7))",
                &[DROP_NOTED, KEEP_OPENED]
            ),
            (
                "can it create an account",
                "Ok(true)",
                &[DROP_NOTED, KEEP_OPENED, KEEP_LEFT]
            ),
            (
                "an account is noted",
                "Ok(())",
                &[DROP_NOTED, KEEP_OPENED, KEEP_NOTED]
            ),
            (
                "the acceptance is noted",
                "Ok(())",
                &[DROP_NOTED, KEEP_OPENED, KEEP_NOTED]
            ),
            (
                "the credential's key",
                r#"Ok("a private key: the one of invite 7")"#,
                &[DROP_NOTED, KEEP_OPENED]
            ),
            (
                "it is rejected",
                "Ok(())",
                &[DROP_NOTED, KEEP_OPENED, DROP_OPENED, KEEP_NOTED]
            ),
        ])
    );
}

#[test]
fn an_acceptance_noted_over_a_record_that_could_not_be_read_reads_back_whole() {
    let mut played = in_hand().keeping(Kept::Noted, "7", UNREADABLE);
    let answer = token::note_accepted(&mut played);
    assert_eq!(
        (answer, played.noted()),
        (Ok(()), Some((false, true, false)))
    );
}

// ---------------------------------------------------------------------------
// THE ACTIVE INVITE, and what is noted of it.

#[test]
fn an_invite_in_hand_is_opened_at_the_node_once_and_then_from_what_is_kept() {
    let mut played = in_hand();
    let first = token::active_id(&mut played);
    let again = token::active_id(&mut played);
    assert_eq!(
        (first, again, played.asked),
        (Ok(Some(7)), Ok(Some(7)), lines(&[ASK_SECRET]))
    );
}

#[test]
fn an_invite_in_hand_that_was_accepted_here_is_no_active_invite_and_the_token_stays() {
    let played = in_hand().keeping(Kept::Noted, "7", &noted(false, true, false));
    assert_eq!(
        outcome(played, token::active_id),
        (Ok(None), lines(&[]), lines(&[]))
    );
}

#[test]
fn a_token_in_hand_that_no_longer_opens_its_invite_is_said_and_never_no_invite() {
    let played = device().keeping(Kept::Tokens, "app-a", link(7, &OTHER_KEY).as_bytes());
    assert_eq!(
        outcome(played, token::active_id),
        (
            refused(Refused::TokenDoesNotOpen),
            lines(&[ASK_SECRET]),
            lines(&[])
        )
    );
}

#[test]
fn a_read_of_the_invite_in_hand_that_failed_is_that_failure_and_never_no_invite() {
    assert_eq!(
        outcome(in_hand().down(), token::active_id),
        (failed(), lines(&[ASK_SECRET]), lines(&[]))
    );
}

#[test]
fn the_credentials_key_is_the_one_that_is_kept_where_one_is() {
    let played = in_hand().keeping(
        Kept::Opened,
        LINK,
        &opened(LATER, "a private key: the kept one"),
    );
    assert_eq!(
        outcome(played, token::credential_key),
        (
            Ok("a private key: the kept one".to_string()),
            lines(&[]),
            lines(&[])
        )
    );
}

#[test]
fn an_invite_with_no_account_left_cannot_create_one() {
    let played = in_hand().with_invite(|invite| invite.left = 0);
    assert_eq!(
        outcome(played, token::can_create),
        (
            Ok(false),
            lines(&[ASK_SECRET, ASK_LEFT]),
            lines(&[KEEP_OPENED, KEEP_LEFT])
        )
    );
}

#[test]
fn an_invite_an_account_was_made_with_here_cannot_create_one_and_the_node_is_not_asked() {
    let played = in_hand().keeping(Kept::Noted, "7", &noted(true, false, false));
    assert_eq!(
        outcome(played, token::can_create),
        (Ok(false), lines(&[ASK_SECRET]), lines(&[KEEP_OPENED]))
    );
}

#[test]
fn an_invite_that_is_gone_when_it_is_asked_what_is_left_cannot_create_an_account() {
    let played = in_hand()
        .keeping(Kept::Opened, LINK, &opened(LATER, PRIVATE_KEY))
        .without_invite();
    assert_eq!(
        outcome(played, token::can_create),
        (Ok(false), lines(&[ASK_LEFT]), lines(&[]))
    );
}

#[test]
fn a_read_of_what_is_left_that_failed_is_that_failure_and_never_cannot() {
    let played = in_hand()
        .keeping(Kept::Opened, LINK, &opened(LATER, PRIVATE_KEY))
        .down();
    assert_eq!(
        outcome(played, token::can_create),
        (failed(), lines(&[ASK_LEFT]), lines(&[]))
    );
}

#[test]
fn what_is_left_is_asked_of_the_node_once_in_a_call() {
    let kept = psio::to_pssz(&CurrentDetails { num_accounts: 0 });
    let played = in_hand().keeping(Kept::Left, "7", &kept);
    assert_eq!(
        outcome(played, token::can_create),
        (Ok(false), lines(&[ASK_SECRET]), lines(&[KEEP_OPENED]))
    );
}

#[test]
fn a_kept_count_that_cannot_be_read_is_read_again_from_the_node_and_written_over() {
    let played = in_hand().keeping(Kept::Left, "7", UNREADABLE);
    assert_eq!(
        outcome(played, token::can_create),
        (
            Ok(true),
            lines(&[ASK_SECRET, ASK_LEFT]),
            lines(&[KEEP_OPENED, KEEP_LEFT])
        )
    );
}

#[test]
fn what_is_noted_of_an_invite_is_added_to_what_was_noted_before() {
    let mut played = in_hand();
    let created = token::note_created(&mut played);
    let accepted = token::note_accepted(&mut played);
    assert_eq!(
        (created, accepted, played.noted()),
        (Ok(()), Ok(()), Some((true, true, false)))
    );
}

#[test]
fn a_rejected_invite_is_noted_as_rejected_and_is_no_active_invite_after() {
    let mut played = in_hand().keeping(Kept::Noted, "7", &noted(true, false, false));
    let answer = token::reject_active(&mut played);
    let after = token::active_id(&mut played);
    assert_eq!(
        (answer, played.noted(), played.opened(), after),
        (Ok(()), Some((true, false, true)), None, Ok(None))
    );
}
