//! An account's number and the names that go with it.
//!
//! An account is a 64-bit number. The number of a name whose compressed
//! form fits 55 bits is that form, and the name is read back from the
//! number alone ("readable"). Every other name is HASHED: the number does
//! not give the name back, its own text is `#` and 13 base32 characters,
//! and the spelling is kept by the Accounts service in the account's row.
//! Every long name is hashed, and some short ones.
//!
//! THE RULE FOR A PLUGIN: hold numbers, compare numbers, and ask for text
//! only to word something for a person ([`crate::host::account_names`]).
//! Never compare an account's text with the user's name: for a hashed
//! account the two are different texts of one account. The user's own
//! number is [`crate::rt::user_number`]; the number of a name a person
//! typed is [`crate::host::account_of`].
//!
//! THE NAMES A PLUGIN WORDS ITS ANSWERS WITH are asked, checked and kept
//! in one place for every plugin: [`kept`].
//!
//! The first half of this file is a plugin's. The second half
//! ([`Directory`], [`typed_number`], [`account_of_answer`]) is WHAT EVERY
//! HOST DOES with the two calls, in one place: the terminal's driver and a
//! played host answer by it, and the browser's host does the same in
//! TypeScript (`packages/shared-ui/lib/account-resolver.ts`). One file of
//! vectors holds them all to it (`tests/data/host-account-names.json`).

pub mod kept;

use crate::account_number as codec;
use crate::{failure, kind};
use std::collections::{HashMap, VecDeque};

/// The bit of a number that says its name is hashed.
const HASHED: u64 = 1 << 63;
/// The eight bits of a number that say which numbered account of its
/// primary it is (`name+3`); 0: the primary itself.
const SUB: u64 = 0xff;

/// An account's number.
///
/// The same 8 bytes as `psibase::AccountNumber`, which this crate cannot
/// name (it is built into the broker, for a target the `psibase` crate's
/// dependencies refuse): a plugin that holds that type passes its `value`
/// (`AccountNumber::new(account.value)`), and reads `value` back.
///
/// IN A RECORD it is what that type is, declared in the same words: 8
/// bytes, the number with its low byte first and nothing around it; the
/// custom type `AccountNumber` in a schema; its own text
/// ([`AccountNumber::text`]) in JSON, and no other text read back. As the
/// key of a map or the element of a set it is ordered BY THE NUMBER, which
/// is not the order of the names.
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::Key,
)]
#[psio(definition_will_not_change, custom = "AccountNumber")]
pub struct AccountNumber {
    pub value: u64,
}

/// The text of a number in JSON: [`AccountNumber::text`] out, and in the
/// text of an account or the empty text of the null account, as
/// `psibase::AccountNumber` reads it. Any other text is refused.
///
/// ITS `from_text` ANSWERS THE NULL ACCOUNT FOR THE EMPTY TEXT, where
/// [`AccountNumber::from_text`] answers none: the chain's type writes the
/// null account as `""` in JSON, and this one reads what that one wrote.
/// NEVER IMPORT THIS TRAIT TO CALL IT BY HAND: use
/// [`AccountNumber::from_text`], which is the one a path to the type
/// finds, with the trait in scope or without.
impl psio::json::TextForm for AccountNumber {
    fn to_text(&self, out: &mut String) {
        out.push_str(&self.text());
    }
    fn from_text(text: &str) -> Option<Self> {
        match codec::account_number_from_str(text) {
            0 if !text.is_empty() => None,
            value => Some(AccountNumber { value }),
        }
    }
}
psio::json_text_form!(AccountNumber);

impl AccountNumber {
    pub const fn new(value: u64) -> AccountNumber {
        AccountNumber { value }
    }

    /// The number of the account `text` is: a name, a name with `+N`, or
    /// the `#` text of a number. None: text that is no account's, AND THE
    /// EMPTY TEXT, which is no account's either (it is the null account's
    /// text in JSON, and only there: the function of the same name of
    /// psio's `TextForm` on this type, which no caller needs by name).
    /// NOTHING IS ASKED: the number of a name nobody registered is a number
    /// all the same. For a name a person typed use
    /// [`crate::host::account_of`], which says whether the account exists.
    pub fn from_text(text: &str) -> Option<AccountNumber> {
        match codec::account_number_from_str(text) {
            0 => None,
            value => Some(AccountNumber { value }),
        }
    }

    /// Whether the number does not give its name back: its text is `#...`,
    /// and its spelling is asked of the host ([`crate::host::account_names`]).
    pub const fn is_hashed(self) -> bool {
        self.value & HASHED != 0
    }

    /// The primary account this is a numbered account of (itself, for a primary).
    pub const fn base(self) -> AccountNumber {
        AccountNumber {
            value: self.value & !SUB,
        }
    }

    /// Which numbered account of its primary this is; 0: the primary.
    pub const fn subaccount(self) -> u8 {
        (self.value & SUB) as u8
    }

    /// The text of the number ALONE, with nothing asked: the name where the
    /// number is readable, `#` and 13 characters where it is hashed, either
    /// with `+N` for a numbered account; empty for the null account (0).
    /// What a hashed account is CALLED is not this: ask the host.
    pub fn text(self) -> String {
        codec::account_number_to_string(self.value)
    }
}

impl From<u64> for AccountNumber {
    fn from(value: u64) -> AccountNumber {
        AccountNumber { value }
    }
}

impl From<AccountNumber> for u64 {
    fn from(number: AccountNumber) -> u64 {
        number.value
    }
}

/// [`AccountNumber::text`].
impl std::fmt::Display for AccountNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

// ---------------------------------------------------------------------
// What every host does

/// The most numbers one `account_names` names. Also the most the Accounts
/// service answers in one request, so a call is at most one request.
pub const MAX_ACCOUNT_NAMES: usize = 64;

/// The most spellings a host keeps FOR ONE ASKING APP. The oldest goes first.
pub const NAMES_KEPT: usize = 2048;

/// The service that keeps the spellings.
pub const ACCOUNTS: &str = "accounts";

/// The query a host reads stored spellings with: GraphQL text for the
/// Accounts service, answered `{"data":{"accountNames":[...]}}` with one
/// entry for each number in order: the stored spelling, or null where no
/// row is stored. The numbers are written as their own text.
pub fn names_query(numbers: &[u64]) -> String {
    let mut query = String::from("{ accountNames(accountNames:[");
    for (i, number) in numbers.iter().enumerate() {
        if i > 0 {
            query.push(',');
        }
        // (A number's text has no character a GraphQL string must escape.)
        query.push('"');
        query.push_str(&codec::account_number_to_string(*number));
        query.push('"');
    }
    query.push_str("]) }");
    query
}

/// The spellings one app's askings brought, the oldest first.
#[derive(Default)]
struct Known {
    names: HashMap<u64, String>,
    order: VecDeque<u64>,
}

impl Known {
    fn keep(&mut self, base: u64, name: String) {
        if self.names.insert(base, name).is_some() {
            return;
        }
        self.order.push_back(base);
        while self.order.len() > NAMES_KEPT {
            if let Some(oldest) = self.order.pop_front() {
                self.names.remove(&oldest);
            }
        }
    }
}

/// The stored spellings a host has read, KEPT APART FOR EACH ASKING APP.
///
/// Never one store for all apps: a plugin has a clock, and an answer that
/// comes without a request to the node is faster than one that needs it.
/// With one store an app could tell which accounts another app had named.
/// So what one app's asking brought is used for that app only, and another
/// app asking the same number has the node asked again.
///
/// A spelling never changes once it is stored, so what is kept is never
/// refreshed. A number with no stored spelling is NOT kept: it is asked
/// again the next time (the account may have been created since).
#[derive(Default)]
pub struct Directory {
    apps: HashMap<String, Known>,
    /// How often everything was dropped ([`Directory::forget`]).
    forgotten: u64,
}

/// One `account_names` on its way: what was asked, what is known of it
/// already, and what the node must be asked ([`Asked::unknown`]).
pub struct Asked {
    numbers: Vec<u64>,
    found: HashMap<u64, String>,
    unknown: Vec<u64>,
    /// [`Directory::forgotten`] when it was asked.
    forgotten: u64,
}

impl Asked {
    /// The hashed primaries whose spelling is not known for the asking app,
    /// each once, in the order first asked: what the node is asked, in ONE
    /// request ([`names_query`]). Empty: nothing is asked of the node.
    pub fn unknown(&self) -> &[u64] {
        &self.unknown
    }
}

impl Directory {
    pub fn new() -> Directory {
        Directory::default()
    }

    /// `app`'s plugin asks the names of `numbers`. REFUSED, with nothing
    /// asked of anybody, for more than [`MAX_ACCOUNT_NAMES`] numbers.
    /// A readable number needs nothing; a hashed one needs its primary's
    /// spelling, which is asked of the node unless THIS APP's part has it.
    pub fn ask(&self, app: &str, numbers: &[u64]) -> Result<Asked, String> {
        if numbers.len() > MAX_ACCOUNT_NAMES {
            return Err(failure(
                kind::HOST,
                format!(
                    "at most {MAX_ACCOUNT_NAMES} accounts are named at once: {} were asked",
                    numbers.len()
                ),
            ));
        }
        let known = self.apps.get(app);
        let mut found = HashMap::new();
        let mut unknown = Vec::new();
        for number in numbers {
            if number & HASHED == 0 {
                continue;
            }
            let base = number & !SUB;
            if found.contains_key(&base) || unknown.contains(&base) {
                continue;
            }
            match known.and_then(|known| known.names.get(&base)) {
                Some(name) => {
                    found.insert(base, name.clone());
                }
                None => unknown.push(base),
            }
        }
        Ok(Asked {
            numbers: numbers.to_vec(),
            found,
            unknown,
            forgotten: self.forgotten,
        })
    }

    /// The answer to `asked`, in the order asked, given what the node said
    /// for [`Asked::unknown`] (`said`: one entry for each, in order; none
    /// where no row is stored; empty where nothing was asked).
    ///
    /// THE NODE'S WORD IS CHECKED: a spelling is taken only if it is a name
    /// whose number is the number asked. Anything else is treated as not
    /// stored, and is neither shown nor kept: a node cannot make a client
    /// word another account's name.
    ///
    /// A hashed account with no stored spelling is answered with the text
    /// of its number (`#...`), and the rest of the batch all the same. A
    /// numbered account is its primary's spelling and `+N`.
    ///
    /// What the node said is kept for `app` unless everything was dropped
    /// since it was asked ([`Directory::forget`]): then the answer is of a
    /// chain no longer followed. It is given, and not kept.
    ///
    /// Fails only where the node's answer is not one entry for each number
    /// asked: then nothing was read.
    pub fn answer(
        &mut self,
        app: &str,
        mut asked: Asked,
        said: &[Option<String>],
    ) -> Result<Vec<String>, String> {
        if said.len() != asked.unknown.len() {
            return Err(failure(
                kind::HOST,
                "the names could not be read: the node did not answer for each account asked",
            ));
        }
        for (base, name) in asked.unknown.iter().zip(said) {
            let Some(name) = name else { continue };
            if !codec::is_account_name(name) || codec::account_number_from_str(name) != *base {
                continue;
            }
            if asked.forgotten == self.forgotten {
                self.apps
                    .entry(app.to_string())
                    .or_default()
                    .keep(*base, name.clone());
            }
            asked.found.insert(*base, name.clone());
        }
        Ok(asked
            .numbers
            .iter()
            .map(|number| {
                let stored = Some(number)
                    .filter(|number| *number & HASHED != 0)
                    .and_then(|number| asked.found.get(&(number & !SUB)));
                match (stored, number & SUB) {
                    (Some(name), 0) => name.clone(),
                    (Some(name), sub) => format!("{name}+{sub}"),
                    (None, _) => codec::account_number_to_string(*number),
                }
            })
            .collect())
    }

    /// Everything kept is dropped, for every app: the chain the spellings
    /// were read from is not the one followed any more (a fork, a reset).
    /// What is on its way from the node is not kept when it comes.
    pub fn forget(&mut self) {
        self.apps.clear();
        self.forgotten += 1;
    }

    /// How many spellings are kept for `app`.
    pub fn kept(&self, app: &str) -> usize {
        self.apps.get(app).map_or(0, |known| known.names.len())
    }
}

/// The number of a spelling A PERSON TYPED, for `account_of`: a name, or a
/// name with `+N`. None, with nothing asked of the node: the empty text,
/// the `#` text of a number (which is no spelling), and whatever else is
/// no name (a capital letter, a space, more than 24 characters).
pub fn typed_number(spelling: &str) -> Option<u64> {
    if spelling.starts_with('#') {
        return None;
    }
    Some(codec::account_number_from_str(spelling)).filter(|number| *number != 0)
}

/// `account_of`'s answer, given what the node said for the ONE number of
/// `spelling` ([`typed_number`], asked with [`names_query`]): the number
/// only where a row is stored under EXACTLY this spelling. No row, or a
/// row whose stored spelling is another (two spellings can have one
/// hashed number, and the first registered holds it): none.
///
/// Fails only where the node's answer is not one entry.
pub fn account_of_answer(
    spelling: &str,
    number: u64,
    said: &[Option<String>],
) -> Result<Option<u64>, String> {
    match said {
        [stored] => Ok(Some(number).filter(|_| stored.as_deref() == Some(spelling))),
        _ => Err(failure(
            kind::HOST,
            "the account could not be read: the node did not answer for the one account asked",
        )),
    }
}

/// A played host's answers to `account_names` and `account_of`, for a
/// plugin's own tests: by the rule above, with a node that has the rows a
/// test gives it. A test's host hands it each request a plugin sends to
/// the host ([`Played::host_call`]) and replies what it answers.
#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub mod testing {
    use super::*;
    use crate::host::api::args;

    /// See the module.
    #[derive(Default)]
    pub struct Played {
        directory: Directory,
        /// What the node answers for a number: `accountNames`' entry.
        rows: HashMap<u64, String>,
        /// Every request the node was made: (the asking app, the numbers asked).
        pub requests: Vec<(String, Vec<u64>)>,
        /// What the HOST ITSELF answers for a number, whatever the rule says.
        host_says: HashMap<u64, String>,
    }

    impl Played {
        pub fn new() -> Played {
            Played::default()
        }

        /// The account `spelling` is registered (a name, or a name with
        /// `+N`): the node has its row. Its number.
        pub fn register(&mut self, spelling: &str) -> AccountNumber {
            let number = typed_number(spelling).expect("a name");
            self.rows.insert(number, spelling.to_string());
            AccountNumber::new(number)
        }

        /// What the node answers for `number`, whatever it is (a node that
        /// answers another account's spelling); none: it has no row.
        pub fn node_says(&mut self, number: u64, said: Option<&str>) {
            match said {
                Some(said) => self.rows.insert(number, said.to_string()),
                None => self.rows.remove(&number),
            };
        }

        /// A HOST THAT DOES NOT KEEP THE RULE: from now on `account_names`
        /// answers `said` for `number`, unchecked (another account's name,
        /// text that is no name); none: it answers by the rule again. For
        /// the test of a plugin that must not believe its host.
        pub fn host_says(&mut self, number: u64, said: Option<&str>) {
            match said {
                Some(said) => self.host_says.insert(number, said.to_string()),
                None => self.host_says.remove(&number),
            };
        }

        fn read(&mut self, app: &str, numbers: &[u64]) -> Vec<Option<String>> {
            self.requests.push((app.to_string(), numbers.to_vec()));
            numbers
                .iter()
                .map(|number| self.rows.get(number).cloned())
                .collect()
        }

        /// The answer to a request `app`'s plugin sent the host: the packed
        /// result or the failure's text. None: `method` is neither of the
        /// two calls, and is the test's own host's to answer.
        pub fn host_call(
            &mut self,
            app: &str,
            method: &str,
            body: &[u8],
        ) -> Option<Result<Vec<u8>, String>> {
            let bad = |e: psio::pssz::PsszError| format!("{method}: bad arguments: {e}");
            match method {
                "account_names" => Some((|| {
                    let a: args::account_names = psio::from_pssz(body).map_err(bad)?;
                    let asked = self.directory.ask(app, &a.numbers)?;
                    let said = match asked.unknown() {
                        [] => Vec::new(),
                        unknown => {
                            let unknown = unknown.to_vec();
                            self.read(app, &unknown)
                        }
                    };
                    let mut names = self.directory.answer(app, asked, &said)?;
                    for (number, name) in a.numbers.iter().zip(names.iter_mut()) {
                        if let Some(said) = self.host_says.get(number) {
                            name.clone_from(said);
                        }
                    }
                    Ok(psio::to_pssz(&names))
                })()),
                "account_of" => Some((|| {
                    let a: args::account_of = psio::from_pssz(body).map_err(bad)?;
                    let number = match typed_number(&a.spelling) {
                        Some(number) => {
                            let said = self.read(app, &[number]);
                            account_of_answer(&a.spelling, number, &said)?
                        }
                        None => None,
                    };
                    Ok(psio::to_pssz(&number))
                })()),
                _ => None,
            }
        }
    }
}
