//! What Mail does with a letter that needs no host: checking what was
//! typed, sealing, the outbox file, opening, and what a view is shown.
//! Everything here is plain code over `psibase_app_keys` (the boxes) and
//! the key directory's types; the plugin (`lib.rs`) only fetches and stores.

use crate::api::{
    Letter, Message, Outbox, Sealed, Sent, ID_LEN, LETTER, MAX_BODY, MAX_OUTBOX, MAX_SUBJECT,
    OWN_COPY,
};
use key_roots_client_api::{self as roots, key_kind, key_state, KeyOf};
use psibase_app_keys as keys;
use psibase_client_plugin::names::AccountNumber;

/// An account's number; None for what is not an account's name.
pub fn number_of(name: &str) -> Option<u64> {
    (!name.is_empty() && name.len() <= 24)
        .then(|| roots::number_of(name))
        .flatten()
}

/// THE ACCOUNT A TEXT IS OF: a name, or the text of a number (for a hashed
/// account `#` and 13 characters, which is how Mail's service says such a
/// sender). None for what is no account's text, and for a numbered
/// account (`name+3`): letters are between primary accounts.
///
/// Two texts are of one account where their NUMBERS are equal
/// (`psibase_client_plugin::names`): a hashed account's name and the text
/// of its number are different texts.
pub fn account(text: &str) -> Option<AccountNumber> {
    AccountNumber::from_text(text).filter(|account| account.subaccount() == 0)
}

fn same_account(one: &str, other: &str) -> bool {
    matches!((account(one), account(other)), (Some(one), Some(other)) if one == other)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

/// WHAT WAS TYPED, CHECKED before anything is asked of anybody: why it is
/// not a letter, in words for the person; or the id it answers (None: none).
pub fn checked(
    user: &str,
    to: &str,
    subject: &str,
    body: &str,
    in_reply_to: &str,
) -> Result<Option<Vec<u8>>, String> {
    if to.is_empty() {
        return Err("Say who the letter is for.".into());
    }
    // WHO IT IS FOR IS AN ACCOUNT, by its name or by the text of its number, and is not the writer under
    // either text: the two are compared by number.
    let Some(receiver) = account(to) else {
        return Err(format!("{to:?} is not a name on this network."));
    };
    if account(user) == Some(receiver) {
        return Err("A letter goes to somebody else.".into());
    }
    if subject.trim().is_empty() && body.trim().is_empty() {
        return Err("The letter is empty.".into());
    }
    if subject.len() > MAX_SUBJECT {
        return Err(format!(
            "The subject is longer than {MAX_SUBJECT} characters."
        ));
    }
    if subject.contains(['\n', '\r']) {
        return Err("The subject is one line.".into());
    }
    if body.len() > MAX_BODY {
        return Err("The letter is too long: 16,000 characters at most.".into());
    }
    if in_reply_to.is_empty() {
        return Ok(None);
    }
    unhex(in_reply_to)
        .filter(|id| id.len() == ID_LEN)
        .map(Some)
        .ok_or_else(|| "What this answers is not a letter.".to_string())
}

pub fn not_sent(state: u8) -> Sent {
    Sent {
        state,
        id: String::new(),
    }
}

/// THE KEY A LETTER TO AN ACCOUNT IS SEALED TO: the app's child of the
/// account's published first-contact key, as the key directory answered
/// it. Mail publishes no key of its own, so the directory answers no
/// other; one that is another kind is refused, not guessed at.
pub fn receiver_key(key: &KeyOf) -> Result<[u8; 33], String> {
    if key.state != key_state::KEY || key.kind != key_kind::FIRST_CONTACT {
        return Err("the receiver's key is not one Mail seals to".into());
    }
    key.key[..]
        .try_into()
        .map_err(|_| "the receiver's key is not a key".to_string())
}

fn scope(chain: &[u8; 32], account: &str, app: &str) -> Result<keys::Scope, String> {
    // (The account by its NUMBER, whichever way the host writes it: a box is bound to the account.)
    let (Some(account), Some(app)) = (self::account(account), number_of(app)) else {
        return Err("not an account's name".into());
    };
    Ok(keys::Scope {
        chain_id: *chain,
        account: account.value,
        app,
    })
}

/// THE LETTER, SEALED TWICE: to the receiver's key in `app` (a box of the
/// kind [`LETTER`], bound to the receiver's account) and to the sender's
/// own key in `app` (of the kind [`OWN_COPY`], bound to the sender's).
/// `eph_to`, `eph_own`: 32 fresh random bytes each, used for one box.
pub fn seal(
    letter: &Letter,
    chain: &[u8; 32],
    app: &str,
    to_key: &[u8; 33],
    own_key: &[u8; 33],
    eph_to: &[u8; 32],
    eph_own: &[u8; 32],
) -> Result<Sealed, String> {
    if eph_to == eph_own {
        return Err("a one-time key is used once".into());
    }
    let packed = psio::to_pssz(letter);
    let failed = |_| "the letter could not be sealed".to_string();
    Ok(Sealed {
        to_box: keys::seal_to(
            to_key,
            &scope(chain, &letter.to, app)?,
            LETTER,
            &packed,
            eph_to,
        )
        .map_err(failed)?,
        own_box: keys::seal_to(
            own_key,
            &scope(chain, &letter.from, app)?,
            OWN_COPY,
            &packed,
            eph_own,
        )
        .map_err(failed)?,
    })
}

/// THE OUTBOX FILE WITH ONE MORE LETTER: `held` is the file as it is (None:
/// there is none yet). A file that is there and is not an outbox is an
/// error: nothing is written over what cannot be read. Past [`MAX_OUTBOX`]
/// bytes the OLDEST letters go.
pub fn added(held: Option<&[u8]>, sealed: Sealed) -> Result<Vec<u8>, String> {
    let mut outbox = match held {
        None => Outbox::default(),
        Some(bytes) => psio::from_pssz::<Outbox>(bytes).map_err(|_| {
            "the letters you already sent to this account cannot be read, so nothing was added"
                .to_string()
        })?,
    };
    outbox.letters.push(sealed);
    let mut packed = psio::to_pssz(&outbox);
    while packed.len() > MAX_OUTBOX && outbox.letters.len() > 1 {
        outbox.letters.remove(0);
        packed = psio::to_pssz(&outbox);
    }
    if packed.len() > MAX_OUTBOX {
        return Err("the letter is too large to store".into());
    }
    Ok(packed)
}

/// The two parts of a box: its one-time key (what the vault is asked about)
/// and the rest. None: it is not a box.
pub fn split(sealed: &[u8]) -> Option<([u8; 33], &[u8])> {
    keys::split_sealed(sealed).ok()
}

/// What a box of the kind `context` held, opened with the secret the vault
/// gave for its one-time key. None: it is not a letter for this key.
pub fn open(secret: &[u8], context: &[u8], boxed: &[u8]) -> Option<Letter> {
    let packed = roots::open_box(secret, context, boxed)?;
    psio::from_pssz::<Letter>(&packed).ok()
}

/// WHETHER AN OPENED LETTER IS WHAT IT WAS FOUND AS: written by `from`
/// (the account in whose files it was) to `to`. Anybody can seal a box to
/// an account's key, and a letter says what it likes about itself: only
/// where it was stored says who wrote it.
///
/// `from` and `to` are each a name or the text of a number, and so is what
/// the letter says: they are compared as accounts ([`account`]), never as
/// text.
pub fn is_for(letter: &Letter, from: &str, to: &str) -> bool {
    same_account(&letter.from, from)
        && same_account(&letter.to, to)
        && letter.id.len() == ID_LEN
        && letter
            .in_reply_to
            .as_ref()
            .map_or(true, |id| id.len() == ID_LEN)
}

/// The most characters of a letter's first line in a list.
pub const FIRST_LINE: usize = 140;

/// How a letter begins: its first line that has words, shortened.
pub fn first_line(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if line.chars().count() <= FIRST_LINE {
        return line.to_string();
    }
    let mut short: String = line.chars().take(FIRST_LINE - 1).collect();
    short.push('…');
    short
}

pub fn message(letter: &Letter, unread: bool) -> Message {
    Message {
        id: hex(&letter.id),
        from: letter.from.clone(),
        to: letter.to.clone(),
        subject: letter.subject.clone(),
        first_line: first_line(&letter.body),
        body: letter.body.clone(),
        time_ms: letter.time_ms,
        // (Until the folder's read says when the device first saw it: `seen::order`.)
        order_ms: letter.time_ms,
        in_reply_to: letter.in_reply_to.as_deref().map(hex).unwrap_or_default(),
        unread,
    }
}

/// The newest first, BY THE TIME EACH IS ORDERED BY (`Message::order_ms`: never later than when the
/// device first saw the letter); two of one time by their ids, so that the order does not change between reads.
pub fn newest_first(mut letters: Vec<Message>) -> Vec<Message> {
    letters.sort_by(|a, b| b.order_ms.cmp(&a.order_ms).then(a.id.cmp(&b.id)));
    letters.dedup_by(|a, b| a.id == b.id && a.from == b.from);
    letters
}

/// A subject for an answer: "Re: " once.
pub fn reply_subject(subject: &str) -> String {
    let subject = subject.trim();
    if subject
        .get(..3)
        .is_some_and(|start| start.eq_ignore_ascii_case("re:"))
    {
        subject.to_string()
    } else {
        format!("Re: {subject}")
    }
}
