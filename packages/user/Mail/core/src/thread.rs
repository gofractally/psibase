//! Threads, by ids as mail has always done it (In-Reply-To, References):
//! `references` begins with the thread's first message and ends with the
//! parent. A thread's key is its first message's id, so two readers who
//! hold different parts of a conversation still put them in one thread.

use crate::wire::{Id, Mail, MAX_REFERENCES};

/// The thread a mail belongs to.
pub fn root(mail: &Mail) -> Id {
    mail.references.first().copied().unwrap_or(mail.id)
}

/// `in_reply_to` and `references` of an answer to `parent`: the first id
/// is kept whatever is dropped from the middle.
pub fn reply_to(parent: &Mail) -> (Option<Id>, Vec<Id>) {
    let mut references = parent.references.clone();
    if references.last() != Some(&parent.id) {
        references.push(parent.id);
    }
    while references.len() > MAX_REFERENCES {
        references.remove(1);
    }
    (Some(parent.id), references)
}

fn stripped(subject: &str) -> &str {
    let mut rest = subject.trim();
    loop {
        let lower = rest.get(..4).map(str::to_ascii_lowercase);
        let cut = match lower.as_deref() {
            Some("re: ") => 4,
            Some("fwd:") => 4,
            Some("fw: ") => 4,
            _ => match rest.get(..3).map(str::to_ascii_lowercase).as_deref() {
                Some("re:") | Some("fw:") => 3,
                _ => return rest,
            },
        };
        rest = rest[cut..].trim_start();
    }
}

/// The subject of an answer: one `Re: `, however many the parent has.
pub fn reply_subject(subject: &str) -> String {
    format!("Re: {}", stripped(subject))
}

pub fn forward_subject(subject: &str) -> String {
    format!("Fwd: {}", stripped(subject))
}

/// Who an answer goes to. `all`: everybody of the parent but oneself.
pub fn reply_recipients(parent: &Mail, me: &str, all: bool) -> (Vec<String>, Vec<String>) {
    // An answer to one's own message goes to whom that went to.
    let to: Vec<String> = if parent.from == me { parent.to.clone() } else { vec![parent.from.clone()] };
    if !all {
        return (to, Vec::new());
    }
    let mut cc: Vec<String> = Vec::new();
    let others = if parent.from == me { parent.cc.iter().collect::<Vec<_>>() } else { parent.to.iter().chain(&parent.cc).collect() };
    for other in others {
        if other != me && !to.contains(other) && !cc.contains(other) {
            cc.push(other.clone());
        }
    }
    (to, cc)
}

/// The text an answer begins with: the parent, quoted.
pub fn quoted(parent: &Mail, when: &str) -> String {
    let mut out = format!("\n\nOn {when}, {} wrote:\n", parent.from);
    for line in parent.body.lines() {
        out.push_str("> ");
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The order of a thread's messages: by the sender's time, then by id.
pub fn order(a: &(u64, Id), b: &(u64, Id)) -> core::cmp::Ordering {
    a.cmp(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(id: u8, from: &str, to: &[&str], cc: &[&str]) -> Mail {
        Mail { id: [id; 16], from: from.into(), to: to.iter().map(|s| s.to_string()).collect(), cc: cc.iter().map(|s| s.to_string()).collect(), ..Mail::default() }
    }

    #[test]
    fn an_answer_is_in_its_parents_thread_and_the_first_id_survives_a_long_one() {
        let first = mail(1, "alice", &["bob"], &[]);
        assert_eq!(root(&first), [1; 16]);
        let mut parent = first.clone();
        for n in 2..40u8 {
            let (in_reply_to, references) = reply_to(&parent);
            assert_eq!(in_reply_to, Some(parent.id));
            let child = Mail { id: [n; 16], in_reply_to, references, ..first.clone() };
            assert_eq!(root(&child), [1; 16]);
            assert!(child.references.len() <= MAX_REFERENCES);
            assert_eq!(child.references.last(), Some(&parent.id));
            parent = child;
        }
    }

    #[test]
    fn subjects_gain_one_prefix() {
        assert_eq!(reply_subject("Lunch"), "Re: Lunch");
        assert_eq!(reply_subject("RE: re: Fwd: Lunch"), "Re: Lunch");
        assert_eq!(forward_subject("Re: Lunch"), "Fwd: Lunch");
        assert_eq!(reply_subject("Regarding"), "Re: Regarding");
    }

    #[test]
    fn reply_goes_to_the_sender_and_reply_all_to_everybody_but_me() {
        let parent = mail(1, "alice", &["bob", "carol"], &["dave", "bob"]);
        assert_eq!(reply_recipients(&parent, "bob", false), (vec!["alice".to_string()], vec![]));
        assert_eq!(reply_recipients(&parent, "bob", true), (vec!["alice".to_string()], vec!["carol".to_string(), "dave".to_string()]));
        // An answer to my own message goes where it went.
        assert_eq!(reply_recipients(&parent, "alice", true), (vec!["bob".to_string(), "carol".to_string()], vec!["dave".to_string()]));
    }

    #[test]
    fn the_parent_is_quoted_line_by_line() {
        let mut parent = mail(1, "alice", &["bob"], &[]);
        parent.body = "one\ntwo".into();
        assert_eq!(quoted(&parent, "Dec 12"), "\n\nOn Dec 12, alice wrote:\n> one\n> two\n");
    }
}
