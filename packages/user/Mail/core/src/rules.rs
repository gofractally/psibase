//! Rules: "if <field> contains <text> then <action>", applied on the
//! device to mail as it arrives. A rule is a mark (`rule/<n>`), so every
//! device of the account has the same ones.

use crate::wire::Mail;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const FIELD_FROM: u8 = 0;
pub const FIELD_TO: u8 = 1;
pub const FIELD_SUBJECT: u8 = 2;
pub const FIELD_BODY: u8 = 3;
/// `contains` is not looked at: the mail has an attachment.
pub const FIELD_HAS_ATTACHMENT: u8 = 4;

pub const ACT_LABEL: u8 = 0;
pub const ACT_STAR: u8 = 1;
/// Skip the inbox.
pub const ACT_ARCHIVE: u8 = 2;
pub const ACT_TRASH: u8 = 3;
pub const ACT_SPAM: u8 = 4;
pub const ACT_MARK_READ: u8 = 5;

pub const MAX_RULES: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Rule {
    /// One of `FIELD_*`.
    pub field: u8,
    #[psio(max = 120)]
    pub contains: String,
    /// One of `ACT_*`.
    pub action: u8,
    /// The label, for `ACT_LABEL`.
    #[psio(max = 48)]
    pub label: String,
}

/// What the rules decide for one mail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub labels: Vec<String>,
    pub star: bool,
    pub archive: bool,
    pub trash: bool,
    pub spam: bool,
    pub read: bool,
}

impl Rule {
    pub fn valid(&self) -> bool {
        self.field <= FIELD_HAS_ATTACHMENT
            && self.action <= ACT_MARK_READ
            && (self.field == FIELD_HAS_ATTACHMENT || !self.contains.trim().is_empty())
            && (self.action != ACT_LABEL || crate::marks::label_name(&self.label))
    }

    pub fn matches(&self, mail: &Mail) -> bool {
        let needle = self.contains.trim().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&needle);
        match self.field {
            FIELD_FROM => has(&mail.from),
            FIELD_TO => mail.to.iter().chain(&mail.cc).any(|to| has(to)),
            FIELD_SUBJECT => has(&mail.subject),
            FIELD_BODY => has(&mail.body),
            FIELD_HAS_ATTACHMENT => !mail.attachments.is_empty(),
            _ => false,
        }
    }
}

/// Every rule that matches acts. Spam wins over the trash, the trash over the archive.
pub fn apply(rules: &[Rule], mail: &Mail) -> Verdict {
    let mut verdict = Verdict::default();
    for rule in rules.iter().filter(|rule| rule.valid() && rule.matches(mail)) {
        match rule.action {
            ACT_LABEL => {
                if !verdict.labels.contains(&rule.label) {
                    verdict.labels.push(rule.label.clone());
                }
            }
            ACT_STAR => verdict.star = true,
            ACT_ARCHIVE => verdict.archive = true,
            ACT_TRASH => verdict.trash = true,
            ACT_SPAM => verdict.spam = true,
            ACT_MARK_READ => verdict.read = true,
            _ => {}
        }
    }
    verdict
}

/// Whether mail from `from` is spam by the person's own marks, before any
/// rule: `spam_from` says yes, `ok_from` says never.
pub fn spam_by_sender(from: &str, spam_from: &[String], ok_from: &[String]) -> Option<bool> {
    if ok_from.iter().any(|a| a == from) {
        return Some(false);
    }
    spam_from.iter().any(|a| a == from).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail() -> Mail {
        Mail { from: "forum".into(), to: vec!["dan".into()], subject: "3 new replies in Light client".into(), body: "alice, frank replied".into(), ..Mail::default() }
    }

    fn rule(field: u8, contains: &str, action: u8, label: &str) -> Rule {
        Rule { field, contains: contains.into(), action, label: label.into() }
    }

    #[test]
    fn every_matching_rule_acts_and_case_is_nothing() {
        let rules = [rule(FIELD_FROM, "FORUM", ACT_LABEL, "Notifications"), rule(FIELD_SUBJECT, "replies", ACT_ARCHIVE, ""), rule(FIELD_BODY, "nobody", ACT_TRASH, ""), rule(FIELD_TO, "dan", ACT_STAR, ""), rule(FIELD_FROM, "forum", ACT_LABEL, "Notifications")];
        let verdict = apply(&rules, &mail());
        assert_eq!(verdict, Verdict { labels: vec!["Notifications".into()], star: true, archive: true, ..Verdict::default() });
    }

    #[test]
    fn has_attachment_looks_at_no_text() {
        let has = rule(FIELD_HAS_ATTACHMENT, "", ACT_MARK_READ, "");
        assert!(has.valid() && !has.matches(&mail()));
        let mut with = mail();
        with.attachments.push(Default::default());
        assert!(apply(&[has], &with).read);
    }

    #[test]
    fn a_rule_that_is_none_does_nothing() {
        assert!(!rule(FIELD_FROM, " ", ACT_STAR, "").valid());
        assert!(!rule(FIELD_FROM, "x", ACT_LABEL, "a/b").valid());
        assert!(!rule(9, "x", ACT_STAR, "").valid());
        assert_eq!(apply(&[rule(9, "forum", ACT_SPAM, "")], &mail()), Verdict::default());
    }

    #[test]
    fn the_persons_own_word_on_a_sender_comes_first() {
        let (spam, ok) = (vec!["frank".to_string(), "erin".to_string()], vec!["erin".to_string()]);
        assert_eq!(spam_by_sender("frank", &spam, &ok), Some(true));
        assert_eq!(spam_by_sender("erin", &spam, &ok), Some(false));
        assert_eq!(spam_by_sender("alice", &spam, &ok), None);
    }
}
