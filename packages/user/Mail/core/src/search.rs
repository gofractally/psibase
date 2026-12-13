//! Search over the device's own copy.
//!
//! [`parse`] reads what a person types into the search field:
//! words (every one must be found, as the beginning of a word of the
//! subject, the text, a name, an address or an attachment's name),
//! `"a phrase"`, `-not`, and the operators `from:` `to:` `subject:`
//! `has:attachment` `label:` `in:` `is:unread|read|starred` `before:`
//! `after:` (a date, `2026-12-11` or `2026/12/11`; the day itself is
//! after, not before) and `net:` (the network of the sender's address).
//! Without `in:`, the trash and spam are left out, as people expect.
//!
//! [`Index`] is the inverted index: word -> the mails that have it, so a
//! search reads only the candidates' rows.

use crate::marks::{Facts, Place};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    /// A word begins with this.
    Word(String),
    /// These words, in this order, next to each other.
    Phrase(String),
    From(String),
    To(String),
    Subject(String),
    HasAttachment,
    Label(String),
    In(Where),
    Unread,
    Read,
    Starred,
    /// Sent before this time (milliseconds).
    Before(u64),
    /// Sent at or after this time.
    After(u64),
    Net(String),
    Not(Box<Term>),
    /// An operator whose value is none (`before:soon`, `in:nowhere`): it matches nothing, so the person sees it did not work.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Spam,
    Archive,
    Anywhere,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub terms: Vec<Term>,
}

/// The pieces of a line: split at spaces, but not inside quotes.
fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut piece = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                piece.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !piece.is_empty() {
                    out.push(std::mem::take(&mut piece));
                }
            }
            c => piece.push(c),
        }
    }
    if !piece.is_empty() {
        out.push(piece);
    }
    out
}

/// Days since 1970-01-01 of a date of the civil calendar.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `2026-12-11` or `2026/12/11` as the first millisecond of that day (UTC).
pub fn date_ms(text: &str) -> Option<u64> {
    let mut parts = text.split(['-', '/']);
    let (year, month, day) = (parts.next()?.parse::<i64>().ok()?, parts.next()?.parse::<i64>().ok()?, parts.next()?.parse::<i64>().ok()?);
    if parts.next().is_some() || !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days(year, month, day) as u64 * 86_400_000)
}

fn unquote(text: &str) -> String {
    text.trim_matches('"').trim().to_lowercase()
}

fn term(piece: &str) -> Option<Term> {
    if let Some(rest) = piece.strip_prefix('-') {
        return term(rest).map(|inner| Term::Not(Box::new(inner)));
    }
    if let Some((operator, value)) = piece.split_once(':') {
        let value = unquote(value);
        let known = match operator.to_ascii_lowercase().as_str() {
            "from" => Some(Term::From(value.clone())),
            "to" | "cc" => Some(Term::To(value.clone())),
            "subject" => Some(Term::Subject(value.clone())),
            "label" => Some(Term::Label(value.clone())),
            "net" => Some(Term::Net(value.clone())),
            "has" => Some(if value == "attachment" { Term::HasAttachment } else { Term::Nothing }),
            "is" => Some(match value.as_str() {
                "unread" => Term::Unread,
                "read" => Term::Read,
                "starred" => Term::Starred,
                _ => Term::Nothing,
            }),
            "in" => Some(match value.as_str() {
                "inbox" => Term::In(Where::Inbox),
                "sent" => Term::In(Where::Sent),
                "drafts" | "draft" => Term::In(Where::Drafts),
                "trash" => Term::In(Where::Trash),
                "spam" => Term::In(Where::Spam),
                "archive" => Term::In(Where::Archive),
                "anywhere" | "all" => Term::In(Where::Anywhere),
                _ => Term::Nothing,
            }),
            "before" => Some(date_ms(&value).map_or(Term::Nothing, Term::Before)),
            "after" => Some(date_ms(&value).map_or(Term::Nothing, Term::After)),
            _ => None,
        };
        if let Some(known) = known {
            return Some(if value.is_empty() { Term::Nothing } else { known });
        }
    }
    if piece.starts_with('"') {
        let phrase = words(&unquote(piece)).join(" ");
        return (!phrase.is_empty()).then_some(Term::Phrase(phrase));
    }
    // A piece that is several words to the index (`light-client`) is a phrase of them.
    let found = words(piece);
    match found.len() {
        0 => None,
        1 => Some(Term::Word(found.into_iter().next().expect("one"))),
        _ => Some(Term::Phrase(found.join(" "))),
    }
}

pub fn parse(text: &str) -> Query {
    Query { terms: pieces(text).iter().filter_map(|piece| term(piece)).collect() }
}

/// The words of a text: lowercase runs of letters and digits.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
}

/// What of a mail is searched.
#[derive(Debug, Clone, Default)]
pub struct Doc {
    /// The sender's address, and the name Profiles gives it.
    pub from: String,
    pub from_name: String,
    /// To and Cc (and Bcc of one's own), addresses and names.
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<String>,
    pub sent_ms: u64,
    /// One's own message.
    pub mine: bool,
    pub draft: bool,
}

impl Doc {
    /// Everything a bare word is looked for in.
    pub fn text(&self) -> String {
        let mut text = format!("{} {} {} {}", self.from, self.from_name, self.subject, self.body);
        for part in self.to.iter().chain(&self.attachments) {
            text.push(' ');
            text.push_str(part);
        }
        text
    }
}

fn has_word(text: &str, prefix: &str) -> bool {
    words(text).iter().any(|word| word.starts_with(prefix))
}

fn has_phrase(text: &str, phrase: &str) -> bool {
    format!(" {} ", words(text).join(" ")).contains(&format!(" {phrase} "))
}

fn contains(text: &str, needle: &str) -> bool {
    text.to_lowercase().contains(needle)
}

fn one(term: &Term, doc: &Doc, facts: &Facts) -> bool {
    match term {
        Term::Word(word) => has_word(&doc.text(), word),
        Term::Phrase(phrase) => has_phrase(&doc.text(), phrase),
        Term::From(who) => contains(&doc.from, who) || contains(&doc.from_name, who),
        Term::To(who) => doc.to.iter().any(|to| contains(to, who)),
        Term::Subject(text) => contains(&doc.subject, text),
        Term::HasAttachment => !doc.attachments.is_empty(),
        Term::Label(label) => facts.labels.iter().any(|have| have.to_lowercase() == *label),
        Term::In(place) => match place {
            Where::Anywhere => true,
            Where::Drafts => doc.draft,
            Where::Trash => facts.place == Place::Trash,
            Where::Spam => facts.place == Place::Spam,
            Where::Archive => facts.place == Place::Archive,
            Where::Sent => doc.mine && !doc.draft && facts.place != Place::Trash,
            Where::Inbox => !doc.mine && !doc.draft && facts.place == Place::Inbox,
        },
        Term::Unread => !facts.read && !doc.mine && !doc.draft,
        Term::Read => facts.read || doc.mine,
        Term::Starred => facts.starred,
        Term::Before(ms) => doc.sent_ms < *ms,
        Term::After(ms) => doc.sent_ms >= *ms,
        Term::Net(network) => doc.from.split_once('@').is_some_and(|(_, net)| net.contains(network.as_str())),
        Term::Not(inner) => !one(inner, doc, facts),
        Term::Nothing => false,
    }
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    fn says_where(&self) -> bool {
        self.terms.iter().any(|term| matches!(term, Term::In(_)))
    }

    /// Whether a mail is an answer: every term holds; and unless the query
    /// says where, it is neither in the trash nor spam, nor deleted.
    pub fn matches(&self, doc: &Doc, facts: &Facts) -> bool {
        if facts.gone {
            return false;
        }
        if !self.says_where() && matches!(facts.place, Place::Trash | Place::Spam) {
            return false;
        }
        self.terms.iter().all(|term| one(term, doc, facts))
    }

    /// The words every answer must have (as beginnings of its words): what the index is asked.
    pub fn needed(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for term in &self.terms {
            match term {
                Term::Word(word) => out.push(word.as_str()),
                Term::Phrase(phrase) => out.extend(phrase.split(' ')),
                _ => {}
            }
        }
        out
    }
}

/// word -> the numbers of the mails whose text has it.
#[derive(Debug, Clone, Default)]
pub struct Index {
    words: BTreeMap<String, BTreeSet<u32>>,
    all: BTreeSet<u32>,
}

impl Index {
    pub fn new() -> Index {
        Index::default()
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn add(&mut self, n: u32, doc: &Doc) {
        self.all.insert(n);
        for word in words(&doc.text()) {
            self.words.entry(word).or_default().insert(n);
        }
    }

    pub fn remove(&mut self, n: u32) {
        if self.all.remove(&n) {
            self.words.retain(|_, set| {
                set.remove(&n);
                !set.is_empty()
            });
        }
    }

    fn with_prefix(&self, prefix: &str) -> BTreeSet<u32> {
        self.words.range(prefix.to_string()..).take_while(|(word, _)| word.starts_with(prefix)).flat_map(|(_, set)| set.iter().copied()).collect()
    }

    /// The mails that can be answers to `query`: those that have every
    /// needed word. (All of them when the query needs no word.) The
    /// caller then holds each to [`Query::matches`].
    pub fn candidates(&self, query: &Query) -> BTreeSet<u32> {
        let mut found: Option<BTreeSet<u32>> = None;
        for word in query.needed() {
            let with = self.with_prefix(word);
            found = Some(match found {
                None => with,
                Some(so_far) => so_far.intersection(&with).copied().collect(),
            });
        }
        found.unwrap_or_else(|| self.all.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Doc {
        Doc {
            from: "bob".into(),
            from_name: "Bob Marsh".into(),
            to: vec!["dan".into(), "carol@far.example".into(), "Carol Diaz".into()],
            subject: "Q4 budget, second draft".into(),
            body: "Grant figure confirmed: it matches what the council passed.".into(),
            attachments: vec!["budget-q4.xlsx".into()],
            sent_ms: date_ms("2026-12-11").unwrap() + 3_600_000,
            mine: false,
            draft: false,
        }
    }

    fn found(text: &str, facts: &Facts) -> bool {
        parse(text).matches(&doc(), facts)
    }

    #[test]
    fn words_are_beginnings_of_words_and_all_must_be_found() {
        let facts = Facts::default();
        assert!(found("budget", &facts) && found("BUDG grant", &facts) && found("marsh", &facts) && found("xlsx", &facts) && found("carol", &facts));
        assert!(!found("udget", &facts), "not the middle of a word");
        assert!(!found("budget lunch", &facts));
        assert!(found("\"second draft\"", &facts) && !found("\"draft second\"", &facts));
        assert!(found("budget -lunch", &facts) && !found("budget -grant", &facts));
        assert!(found("", &facts), "nothing asked: everything");
    }

    #[test]
    fn the_operators() {
        let mut facts = Facts::default();
        assert!(found("from:bob", &facts) && found("from:marsh", &facts) && !found("from:dan", &facts));
        assert!(found("to:dan", &facts) && found("to:carol@far", &facts) && found("to:\"carol diaz\"", &facts) && !found("to:bob", &facts));
        assert!(found("subject:q4", &facts) && !found("subject:grant", &facts));
        assert!(found("has:attachment", &facts) && !found("-has:attachment", &facts));
        assert!(found("is:unread", &facts) && !found("is:read", &facts) && !found("is:starred", &facts));
        facts.read = true;
        facts.starred = true;
        facts.labels = vec!["Work".into(), "To do".into()];
        assert!(!found("is:unread", &facts) && found("is:read is:starred", &facts));
        assert!(found("label:work", &facts) && found("label:\"to do\"", &facts) && !found("label:fractally", &facts));
        assert!(found("after:2026-12-11", &facts) && found("before:2026/12/12", &facts) && !found("before:2026-12-11", &facts) && !found("after:2026-12-12", &facts));
        assert!(!found("before:soon", &facts) && !found("in:nowhere", &facts) && !found("from:", &facts), "an operator with no value finds nothing");
        assert!(found("in:inbox", &facts) && !found("in:sent", &facts) && !found("in:drafts", &facts));
    }

    #[test]
    fn the_trash_and_spam_are_searched_only_when_asked() {
        let mut facts = Facts { place: Place::Trash, ..Facts::default() };
        assert!(!found("budget", &facts) && found("budget in:trash", &facts) && found("budget in:anywhere", &facts) && !found("budget in:inbox", &facts));
        facts.place = Place::Spam;
        assert!(!found("budget", &facts) && found("in:spam", &facts));
        facts.gone = true;
        assert!(!found("in:anywhere", &facts), "deleted for good");
    }

    #[test]
    fn the_senders_network() {
        let mut far = doc();
        far.from = "erin@psinet.example".into();
        assert!(parse("net:psinet").matches(&far, &Facts::default()));
        assert!(!parse("net:psinet").matches(&doc(), &Facts::default()));
    }

    #[test]
    fn dates() {
        assert_eq!(date_ms("1970-01-01"), Some(0));
        assert_eq!(date_ms("1970-01-02"), Some(86_400_000));
        assert_eq!(date_ms("2000-03-01"), Some(951_868_800_000));
        assert_eq!(date_ms("2026-12-11"), Some(1_796_947_200_000));
        assert_eq!(date_ms("2026-13-01"), None);
        assert_eq!(date_ms("tomorrow"), None);
    }

    #[test]
    fn the_index_names_the_candidates() {
        let mut index = Index::new();
        index.add(1, &doc());
        let mut other = doc();
        other.subject = "Lunch on Thursday?".into();
        other.body = "Are you free around noon".into();
        other.attachments.clear();
        index.add(2, &other);
        let ids = |text: &str| index.candidates(&parse(text)).into_iter().collect::<Vec<_>>();
        assert_eq!(ids("budget"), [1]);
        assert_eq!(ids("lun"), [2]);
        assert_eq!(ids("bob"), [1, 2]);
        assert_eq!(ids("bob lunch"), [2]);
        assert_eq!(ids("\"second draft\""), [1]);
        assert_eq!(ids("is:unread"), [1, 2], "no word needed: all");
        assert_eq!(ids("nothing"), Vec::<u32>::new());
        let mut index = index;
        index.remove(1);
        assert_eq!(index.candidates(&parse("bob")).into_iter().collect::<Vec<_>>(), [2]);
        assert_eq!(index.len(), 1);
    }
}
