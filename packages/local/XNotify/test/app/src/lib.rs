//! A test app for x-notify (gofractally/psibase#2854), and THE EXAMPLE OF
//! AN APP THAT SAYS HOW ITS MARKED EVENTS READ (`../../../README.md`).
//!
//! x-notify asks the server an app registered with the chain's HTTP
//! service: it calls the server's action
//! `noticeFor(account, kind, data) -> Option<NoticeText>` with whose
//! notice it is, the event's type as a socket carries it, and the event's
//! data. The server answers a title, a line of text and a path within the
//! app; or nothing, for an event it has no words for.
//!
//! WHO ASKS IS THE CALLER. x-notify calls the action itself, so the
//! sender is `x-notify`. Anybody can put the same action in a
//! transaction and name any account: a server that would say anything
//! about an account that the event does not say answers `x-notify` and
//! nobody else, as here.
//!
//! A SERVER IS ASKED ONLY IF THE SCHEMA IT PUBLISHED DECLARES THE ACTION
//! (the package's install publishes it: nothing more to do than to have
//! the action). One WHOSE CODE DIES WHEN ASKED, or is still running
//! after a quarter of a second, IS NOT ASKED AGAIN FOR AN HOUR: for an
//! event it does not know, it answers nothing.
//!
//! This one reads an event's data as words that say what to answer, so
//! that x-notify's tests can have an app that answers well, one that
//! answers what is not allowed, one that has no answer, one whose code
//! dies and one whose code never comes back.
#![allow(non_snake_case)]

/// How an event reads.
#[derive(
    Debug,
    Clone,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NoticeText {
    /// 80 characters at most are shown.
    pub title: String,
    pub text: String,
    /// Where a press goes, within the app: empty, or from a single `/`.
    pub path: String,
}

#[psibase::service(name = "ntf-app")]
pub mod service {
    use crate::NoticeText;
    use psibase::*;

    const X_NOTIFY: AccountNumber = account!("x-notify");

    #[action]
    fn noticeFor(account: AccountNumber, kind: u64, data: Vec<u8>) -> Option<NoticeText> {
        if get_sender() != X_NOTIFY {
            return None;
        }
        // An event numbered 128: code that never comes back. (For a real
        // node, which ends it at its limit; a simulated node has none.)
        if kind & 0xffff == 0x80 {
            #[allow(clippy::empty_loop)]
            loop {}
        }
        let words = String::from_utf8_lossy(&data).to_string();
        let (what, rest) = words.split_once(' ').unwrap_or((&words, ""));
        let says = |title: &str, text: &str, path: &str| {
            Some(NoticeText {
                title: title.to_string(),
                text: text.to_string(),
                path: path.to_string(),
            })
        };
        match what {
            // An app that answers well: what the event's data says, for
            // the account it is told the notice is of.
            "paid" => says(
                &format!("Paid {rest}"),
                &format!("{account} was paid {rest} (event {kind})"),
                &format!("/payment/{rest}"),
            ),
            // More words than a notice has room for.
            "long" => says(&"t".repeat(200), &"é".repeat(200), "/long"),
            // A press that would leave the app.
            "away" => says("Look", "here", rest),
            // A line with a control character: not an answer.
            "escape" => says("Look", "a\u{1b}[31m red line", "/x"),
            // No title: not an answer.
            "wordless" => says("", "no title", "/x"),
            "silent" => None,
            "dies" => abort_message("the test app's code dies"),
            _ => says(&words, "", ""),
        }
    }

    #[action]
    fn serveSys(_request: HttpRequest) -> Option<HttpReply> {
        None
    }
}
