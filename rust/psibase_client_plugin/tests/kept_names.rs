//! The names a plugin keeps (`names::kept`, gofractally/psibase#2880): a
//! plugin that words lists of accounts from their numbers, with the
//! played host answering what it asks. Each test names the fault it is
//! there to catch.

use pcp::envelope::{Envelope, ERROR, HOST, OK};
use pcp::host::api::args;
use pcp::names::kept;
use pcp::names::testing::Played;
use pcp::names::{AccountNumber, MAX_ACCOUNT_NAMES};
use pcp::rt::testing as played;
use pcp::{interface, Result};
use psibase_client_plugin as pcp;

interface! {
    pub trait Api = "wallet" {
        /// The names of these accounts, worded from what is held.
        fn said(numbers: Vec<u64>) -> Vec<String>;
        /// The same, worded in a read that asks the host something else
        /// (`account_of`) AFTER it has written the accounts.
        fn read(numbers: Vec<u64>) -> Vec<String>;
        /// The same, the names learned first and written once.
        fn learned(numbers: Vec<u64>) -> Vec<String>;
    }
}

struct Wallet;

fn write(numbers: &[u64]) -> Vec<String> {
    numbers.iter().map(|n| kept::written(*n)).collect()
}

impl ApiHandler for Wallet {
    async fn said(&self, numbers: Vec<u64>) -> Result<Vec<String>> {
        kept::worded_now(|| write(&numbers)).await
    }
    async fn read(&self, numbers: Vec<u64>) -> Result<Vec<String>> {
        kept::worded(|| async {
            let out = write(&numbers);
            pcp::host::account_of("alice").await?;
            Ok(out)
        })
        .await
    }
    async fn learned(&self, numbers: Vec<u64>) -> Result<Vec<String>> {
        kept::learn_of(numbers.iter().copied()).await?;
        Ok(write(&numbers))
    }
}

fn dispatcher(message: pcp::Incoming) -> pcp::LocalFuture<Result<Vec<u8>>> {
    Box::pin(async move { api_dispatch(&Wallet, &message.method, &message.body).await })
}

/// The played host and what the plugin asked of it.
#[derive(Default)]
struct Host {
    played: Played,
    /// Every `account_names` the plugin called: the numbers of each.
    calls: Vec<Vec<u64>>,
    /// While set: `account_names` fails with these words.
    fail: Option<String>,
    request: u64,
}

impl Host {
    /// A module as new, signed in as `user`.
    fn new(user: &str) -> Host {
        played::reset();
        kept::as_new();
        played::login(dispatcher, user, "wallet", "c0ffee");
        played::sent();
        Host::default()
    }

    /// Answers one thing the plugin asked of the host.
    fn answer(&mut self, envelope: &Envelope) {
        assert!(envelope.to == HOST && envelope.request != 0, "{envelope:?}");
        if envelope.method == "account_names" {
            let asked: args::account_names = psio::from_pssz(&envelope.body).unwrap();
            self.calls.push(asked.numbers);
            if let Some(why) = &self.fail {
                played::reply(dispatcher, envelope.request, ERROR, psio::to_pssz(why));
                return;
            }
        }
        match self
            .played
            .host_call("wallet", &envelope.method, &envelope.body)
            .expect("the plugin asks the host only about accounts")
        {
            Ok(body) => played::reply(dispatcher, envelope.request, OK, body),
            Err(why) => played::reply(dispatcher, envelope.request, ERROR, psio::to_pssz(&why)),
        }
    }

    /// Answers what the plugin asks until it asks nothing more; the
    /// replies it sent, by the request each answers.
    fn serve(&mut self) -> Vec<(u64, std::result::Result<Vec<String>, String>)> {
        let mut replies = Vec::new();
        loop {
            let sent = played::sent();
            if sent.is_empty() {
                return replies;
            }
            for envelope in sent {
                match envelope.in_reply_to {
                    Some(request) => replies.push((request, result(&envelope))),
                    None => self.answer(&envelope),
                }
            }
        }
    }

    fn ask(&mut self, method: &str, numbers: &[u64]) -> u64 {
        self.request += 1;
        played::request(
            dispatcher,
            "wallet/view",
            self.request,
            method,
            psio::to_pssz(&(numbers.to_vec(),)),
        );
        self.request
    }

    /// One call of the plugin, the host answering all it asks.
    fn call(&mut self, method: &str, numbers: &[u64]) -> std::result::Result<Vec<String>, String> {
        let request = self.ask(method, numbers);
        let mut replies = self.serve();
        assert_eq!(replies.len(), 1, "one answer to one call");
        assert_eq!(replies[0].0, request);
        replies.remove(0).1
    }

    fn said(&mut self, numbers: &[u64]) -> Vec<String> {
        self.call("said", numbers).expect("worded")
    }
}

fn result(envelope: &Envelope) -> std::result::Result<Vec<String>, String> {
    if envelope.method == OK {
        Ok(psio::from_pssz(&envelope.body).unwrap())
    } else {
        Err(psio::from_pssz(&envelope.body).unwrap())
    }
}

/// A name that is hashed (every long name is): the text of its number
/// does not give it back.
fn name(i: usize) -> String {
    format!("kept-account-number-{i:04}")
}

/// A scene of `count` registered accounts with hashed names: their numbers.
fn scene(host: &mut Host, count: usize) -> Vec<u64> {
    (0..count)
        .map(|i| {
            let number = host.played.register(&name(i));
            assert!(number.is_hashed());
            number.value
        })
        .collect()
}

/// THE FAULT (#2880, 1): the bound on the kept names held INSIDE the loop
/// that asks 64 at a time, so that a page whose asking crosses the bound
/// lets go of the names its own earlier calls had just learned, and says
/// `#...` for accounts the host had named.
#[test]
fn a_page_that_crosses_the_bound_says_every_name_the_host_gave() {
    let mut host = Host::new("alice");
    let count = kept::MOST_KEPT + 104;
    let numbers = scene(&mut host, count);
    for (page, accounts) in numbers.chunks(100).enumerate() {
        let names: Vec<String> = (page * 100..page * 100 + accounts.len())
            .map(name)
            .collect();
        assert_eq!(host.said(accounts), names, "page {page}");
        // (Two calls for a page of 100, and each account asked once.)
        let calls: Vec<Vec<u64>> = host.calls.drain(..).collect();
        let mut sorted = accounts.to_vec();
        sorted.sort_unstable();
        assert_eq!(calls.concat(), sorted, "page {page}");
        assert!(kept::kept() <= kept::MOST_KEPT, "page {page}");
    }
    // The bound was crossed, and the names learned last are still there.
    assert_eq!(kept::kept(), kept::MOST_KEPT);
    let last = &numbers[count - 100..];
    host.said(last);
    assert!(host.calls.is_empty(), "the last page's names are kept");
}

/// THE FAULT: an answer that names more accounts than are kept is worded
/// with `#...` for some (the bound applied while it is asked), or what is
/// kept grows with every such answer (no bound at all).
#[test]
fn one_answer_of_more_accounts_than_are_kept_is_worded_whole_and_the_bound_holds_after() {
    let mut host = Host::new("alice");
    let count = kept::MOST_KEPT + 104;
    let numbers = scene(&mut host, count + 1);
    let (crowd, one) = numbers.split_at(count);
    let names: Vec<String> = (0..count).map(name).collect();
    for method in ["said", "learned"] {
        kept::as_new();
        host.calls.clear();
        assert_eq!(host.call(method, crowd).unwrap(), names, "{method}");
        assert_eq!(
            host.calls.len(),
            count.div_ceil(MAX_ACCOUNT_NAMES),
            "{method}"
        );
        // The next asking makes room before it begins.
        assert_eq!(host.call(method, one).unwrap(), [name(count)], "{method}");
        assert!(
            kept::kept() <= kept::MOST_KEPT,
            "{method}: {}",
            kept::kept()
        );
        // And the crowd is worded whole again.
        assert_eq!(host.call(method, crowd).unwrap(), names, "{method}");
    }
}

/// THE FAULT (#2880, 2): what the host says for a number believed
/// whatever it is: another account's name written for an account.
#[test]
fn what_the_host_says_is_taken_only_if_it_is_a_name_of_the_number_asked() {
    let mut host = Host::new("alice");
    let numbers = scene(&mut host, 2);
    let (victim, other) = (numbers[0], numbers[1]);
    let text = AccountNumber::new(victim).text();
    assert!(text.starts_with('#') && text.len() == 14, "{text}");
    for lie in [
        // Another hashed account's name, a readable account's name, a
        // numbered account of the right primary, and text that is no name.
        name(1),
        "alice".to_string(),
        format!("{}+3", name(0)),
        "Not A Name".to_string(),
        String::new(),
    ] {
        kept::as_new();
        host.calls.clear();
        host.played.host_says(victim, Some(&lie));
        assert_eq!(
            host.said(&[victim, other]),
            [text.clone(), name(1)],
            "{lie:?}"
        );
        assert_eq!(kept::kept(), 1, "{lie:?}: only the true name is kept");
        // It is not kept as anything: the account is asked again, alone,
        // and a host that then answers by the rule is believed.
        host.played.host_says(victim, None);
        host.calls.clear();
        assert_eq!(host.said(&[victim, other]), [name(0), name(1)], "{lie:?}");
        assert_eq!(host.calls, [vec![victim]], "{lie:?}");
    }
    // A numbered account's name is its primary's with `+N`: that is a name of its number.
    assert_eq!(host.said(&[victim | 3]), [format!("{}+3", name(0))]);
}

/// THE FAULTS: the host asked for an account whose number reads back or
/// for the user's own; an account asked more than once in one wording, or
/// one at a time, or more than 64 a call; an account the host has no name
/// for asked again and again in one wording, or kept as its `#` text and
/// never asked again.
#[test]
fn accounts_are_asked_together_in_order_once_and_only_those_that_need_it() {
    let me = "a-very-long-users-name";
    let mut host = Host::new(me);
    let mine = host.played.register(me).value;
    let alice = host.played.register("alice").value;
    let numbers = scene(&mut host, 130);
    let nobody = AccountNumber::of_account("nobody-registered-this")
        .unwrap()
        .value;
    assert!(AccountNumber::new(mine).is_hashed() && !AccountNumber::new(alice).is_hashed());

    // Readable accounts and the user's own: nobody is asked.
    assert_eq!(host.said(&[mine, alice, 0]), [me, "alice", ""]);
    assert_eq!(host.call("learned", &[mine, alice]).unwrap(), [me, "alice"]);
    assert!(host.calls.is_empty(), "{:?}", host.calls);

    // The scene backwards and twice over, with the rest between.
    let mut asked: Vec<u64> = numbers.iter().rev().copied().collect();
    asked.extend([nobody, mine, alice]);
    asked.extend(numbers.iter().copied());
    let said = host.said(&asked);
    for (number, word) in asked.iter().zip(&said) {
        let expected = match *number {
            n if n == nobody => AccountNumber::new(nobody).text(),
            n if n == mine => me.to_string(),
            n if n == alice => "alice".to_string(),
            n => name(numbers.iter().position(|m| *m == n).unwrap()),
        };
        assert_eq!(*word, expected);
    }
    let mut sorted: Vec<u64> = numbers.clone();
    sorted.push(nobody);
    sorted.sort_unstable();
    assert_eq!(host.calls.concat(), sorted, "each once, by number");
    assert_eq!(
        host.calls.iter().map(Vec::len).collect::<Vec<_>>(),
        [MAX_ACCOUNT_NAMES, MAX_ACCOUNT_NAMES, 3]
    );

    // Again: what was named is kept; what the host had no name for is asked again, once.
    host.calls.clear();
    assert_eq!(host.said(&asked), said);
    assert_eq!(host.calls, [vec![nobody]]);
    // It is registered by then: its name.
    host.played.register("nobody-registered-this");
    host.calls.clear();
    assert_eq!(host.said(&[nobody]), ["nobody-registered-this"]);
    assert_eq!(host.calls, [vec![nobody]]);
}

/// THE FAULT: a failing host hidden behind the text of the number.
#[test]
fn a_host_call_that_fails_is_the_wordings_failure_in_the_hosts_words() {
    let mut host = Host::new("alice");
    let numbers = scene(&mut host, 70);
    host.fail = Some("the node is not there".to_string());
    for method in ["said", "read", "learned"] {
        let why = host.call(method, &numbers).unwrap_err();
        assert!(why.contains("the node is not there"), "{method}: {why}");
    }
    // (The first call failed each time: the second was not made.)
    assert_eq!(host.calls.len(), 3);
    assert_eq!(kept::kept(), 0);
    host.fail = None;
    host.calls.clear();
    let names: Vec<String> = (0..70).map(name).collect();
    assert_eq!(host.call("read", &numbers).unwrap(), names);
    assert_eq!(host.calls.len(), 2);
}

/// THE FAULT: two answers worded at once, where the one that reads wrote
/// an account before the other asked the host for it: the first finds
/// nothing left to ask and says `#...` for an account whose name the
/// module holds by then.
#[test]
fn an_answer_worded_while_another_learned_its_accounts_says_their_names() {
    let mut host = Host::new("alice");
    let numbers = scene(&mut host, 1);
    // The reading answer writes the account and waits for the host.
    let reading = host.ask("read", &numbers);
    let waiting = played::sent();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].method, "account_of");
    // Another answer names the same account and is worded whole.
    assert_eq!(host.said(&numbers), [name(0)]);
    // The first goes on: it is worded again, with the name.
    host.answer(&waiting[0]);
    let replies = host.serve();
    assert_eq!(replies, [(reading, Ok(vec![name(0)]))]);
    assert_eq!(host.calls, [numbers.clone()], "asked of the host once");
}
