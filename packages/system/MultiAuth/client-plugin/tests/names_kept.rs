//! THE NAMES THE PLUGIN KEEPS (gofractally/psibase#2880): what a page is
//! told of many accounts read a page at a time, and what the plugin
//! believes of what its host says an account is called.
//!
//! EVERY SCENE IS PLAYED TWICE: once with a signed-in account whose number
//! gives its name back, and once with one whose name is hashed. Each play
//! has the plugin as newly loaded (a thread of its own: what a plugin keeps
//! is its instance's). Accounts are held and compared by NUMBER; the page
//! hands them as the texts of their numbers, as the service says them.

mod common;

use common::{Host, Node, APP, VIEW};
use psibase_client_plugin::AccountNumber;

/// Who is signed in: an account whose number gives its name back, and one
/// whose name is hashed.
const SIGNED_IN: [&str; 2] = ["alice", "tkbznonku"];

/// The scene, once for each of [`SIGNED_IN`] and each of `kinds`.
fn each<K: Sync>(kinds: &[K], play: impl Fn(&str, &K) + Sync) {
    for user in SIGNED_IN {
        assert_eq!(
            AccountNumber::of_account(user).unwrap().is_hashed(),
            user != "alice"
        );
        for kind in kinds {
            let play = &play;
            let played = std::thread::scope(|scope| scope.spawn(move || play(user, kind)).join());
            if let Err(panic) = played {
                std::panic::resume_unwind(panic);
            }
        }
    }
}

/// The plugin, started with `user` signed in and no shared account.
fn host_of(user: &str) -> Host {
    let mut node = Node::default();
    node.reader = user.to_string();
    Host::start_with(node, user, false)
}

/// A name that is hashed (every long name is): the text of its number does
/// not give it back.
fn name(i: usize) -> String {
    format!("kept-account-number-{i:04}")
}

/// `count` registered accounts with hashed names.
fn scene(host: &mut Host, count: usize) -> Vec<AccountNumber> {
    (0..count)
        .map(|i| {
            let account = host.names.register(&name(i));
            assert!(account.is_hashed());
            account
        })
        .collect()
}

/// What the app's own page is told these accounts are called (`names`),
/// handed each as the text of its number.
fn told(host: &mut Host, accounts: &[AccountNumber]) -> Result<Vec<String>, String> {
    let asked: Vec<String> = accounts.iter().map(|account| account.text()).collect();
    let request = host.send(APP, VIEW, "names", psio::to_pssz(&(asked,)));
    host.reply(request)
        .expect("an answer")
        .map(|bytes| psio::from_pssz::<Vec<String>>(&bytes).unwrap())
}

/// THE FAULT (#2880, 1): the names that are kept were let go of INSIDE the
/// loop that asks the host 64 accounts at a time. A page whose asking
/// crossed the most that are kept lost the names its own first call had
/// just learned, and said `#...` for accounts the host had named.
#[test]
fn accounts_read_a_page_at_a_time_past_the_most_names_kept_are_each_told_by_name() {
    each(&[()], |user, _| {
        let mut host = host_of(user);
        let accounts = scene(&mut host, 4100);
        for (page, of_page) in accounts.chunks(100).enumerate() {
            let names: Vec<String> = (page * 100..page * 100 + of_page.len()).map(name).collect();
            assert_eq!(
                told(&mut host, of_page),
                Ok(names),
                "page {page}, {user} signed in"
            );
        }
    });
}

/// THE FAULT (#2880, 2; #2718): whatever the host said for a number was
/// kept and shown, so long as it was not the number's own text: another
/// account's name written for an account, or text that is no name at all.
#[test]
fn what_the_host_says_an_account_is_called_is_told_only_if_it_is_a_name_of_that_account() {
    let lies = [
        // Another hashed account's name; a name that reads back from its own
        // number; a numbered account of the right name; text that is no
        // name; nothing.
        name(1),
        "bob".to_string(),
        format!("{}+3", name(0)),
        "Not A Name".to_string(),
        String::new(),
    ];
    each(&lies, |user, lie| {
        let mut host = host_of(user);
        let accounts = scene(&mut host, 2);
        let victim = accounts[0];
        // THE HOST SAYS `lie` FOR THE FIRST ACCOUNT. It is no name of that
        // account: the account is told as the text of its number, and the
        // other by its name.
        host.names.host_says(victim.value, Some(lie));
        assert_eq!(
            told(&mut host, &accounts),
            Ok(vec![victim.text(), name(1)]),
            "{lie:?}, {user} signed in"
        );
        // AND IT IS NOT KEPT AS ANYTHING: asked again, the host is asked for
        // that account alone, and what a host that keeps the rule says then
        // is believed.
        host.names.host_says(victim.value, None);
        let before = host.name_calls.len();
        assert_eq!(
            told(&mut host, &accounts),
            Ok(vec![name(0), name(1)]),
            "{lie:?}, {user} signed in"
        );
        assert_eq!(
            host.name_calls[before..],
            [vec![victim.value]],
            "{lie:?}, {user} signed in"
        );
    });
}
