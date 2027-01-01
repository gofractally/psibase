//! The profile of an account whose name does not fit its number, as that
//! account itself reads it.
//!
//! gofractally/psibase#2718 (item 9). An account is a NUMBER. A name that
//! does not fit the number is hashed: the number's own text is `#` and 13
//! characters, and is never the name. The host signs the plugin in with
//! the NAME; the profiles service says whose profile changed by the
//! NUMBER, and serves a picture at the text of the number. So what the
//! plugin holds of an account is held by the account's number, and whether
//! an account is the signed-in one is said by comparing numbers: the
//! account's own change, made here or elsewhere, is its own.
//!
//! Every round is played for an account whose name is hashed and for one
//! whose name reads back, and both are to say the same. No node and no
//! broker: the host of `common` is played, which answers as the service
//! does (an account is read by its number, whichever text names it).
//! Each test names the fault it is there to catch.
//!
//! AN APP IS AN ACCOUNT TOO (the last part of this file). The broker
//! names the app that calls by its NAME; what the user decided about an
//! app is kept under the text of the app's NUMBER. An app whose name is
//! hashed is the same app under both, and is looked for by its number.

mod common;

use common::{changed, Host, Prepared, VIEW};
use profiles_client_plugin::api::{Profile, Words};
use profiles_client_plugin::Asked;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::OK;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Write;
use serde_json::{json, Value};

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An account as the profiles service writes it: the text of its number.
fn written(name: &str) -> String {
    account(name).to_string()
}

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
        assert_eq!(account(&written(name)), account(name));
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(written(READABLE), READABLE);
    assert_ne!(account(HASHED), account(OTHER_HASHED));
}

/// Who is signed in, and the text its own account is asked about by: its
/// name; and, for the one whose name is hashed, the text of its number too.
fn readers() -> Vec<(&'static str, String)> {
    vec![
        (HASHED, HASHED.to_string()),
        (HASHED, written(HASHED)),
        (READABLE, READABLE.to_string()),
    ]
}

/// Plays each case on a thread of its own. What the plugin holds is its
/// module's, which in these tests is the thread's: a second sign-in on the
/// same thread would be answered from what the first one held. (The
/// thread has the test's name, so that what fails is said as the test's.)
fn each<T: Send + 'static>(cases: impl IntoIterator<Item = T>, play: fn(T)) {
    let test = std::thread::current()
        .name()
        .unwrap_or("a case")
        .to_string();
    for case in cases {
        let played = std::thread::Builder::new()
            .name(test.clone())
            .spawn(move || play(case))
            .expect("a thread")
            .join();
        if let Err(panic) = played {
            std::panic::resume_unwind(panic);
        }
    }
}

const ME: &str = "{ me { account displayName bio picture pictureBlock provider } }";
/// The user's own profile, and the same account's as anybody's is asked for.
const OWN: &str = "query($account: String!) { me { account displayName bio } profile(account: $account) { displayName bio } }";
/// The user's own provider, and the same account's as anybody's is asked for.
const OWN_PROVIDER: &str =
    "query($account: String!) { me { provider } provider(account: $account) }";
/// The user's own profile, and two other accounts' profiles and providers.
const OTHERS: &str = "query($a: String!, $b: String!) { me { displayName provider picture } a: profile(account: $a) { displayName picture } b: profile(account: $b) { displayName picture } pa: provider(account: $a) pb: provider(account: $b) }";

fn save(host: &mut Host, words: Option<(&str, &str)>, provider: Option<&str>) -> u64 {
    host.send(
        "profiles",
        VIEW,
        "save",
        psio::to_pssz(&(
            words.map(|(name, bio)| Words {
                display_name: name.to_string(),
                bio: bio.to_string(),
            }),
            provider.map(str::to_string),
        )),
    )
}

fn profile(host: &mut Host, account: &str) -> Option<Profile> {
    psio::from_pssz(
        &host
            .view("profile", psio::to_pssz(&(account.to_string(),)))
            .unwrap(),
    )
    .unwrap()
}

/// THE WHOLE ROUND of an account's own change, as the query `text` says
/// it: the press, the change shown at once as not yet confirmed, the
/// block's event of it, the transaction's answer, confirmed and said
/// once; in both orders of the last two. `said`: every place the answer
/// says the account's display name, each of which is to say the same.
fn the_whole_round(
    who: &str,
    user: &str,
    text: &str,
    values: &str,
    said: &dyn Fn(&Value) -> Vec<Value>,
) {
    let mut host = Host::start_as(user);
    host.node_has(user, "Tk", "before");
    let query = Prepared::new(text);
    let page = host.open("profiles", VIEW, query.request(values));
    let places = said(&query.read(&host.item(page).answer)["data"]).len();
    let says = |item: &Live| said(&query.read(&item.answer)["data"]);
    let all = |words: &str| vec![json!(words); places];
    host.serve();

    // THE PRESS: shown at once, as not yet confirmed, in every place.
    host.hold_transactions = true;
    let saving = save(&mut host, Some(("Tk B.", "after")), None);
    let item = host.item(page);
    assert!(item.pending, "{who}");
    assert_eq!(says(&item), all("Tk B."), "{who}: at the press");
    // THE BLOCK'S EVENT of it comes before the transaction's answer:
    // whatever is said meanwhile is the change, not yet confirmed.
    host.block(
        42,
        vec![changed(user, Some(("Tk B.", "after")), None, None)],
    );
    for item in host.items(page) {
        assert_eq!(
            (says(&item), item.pending),
            (all("Tk B."), true),
            "{who}: between the event and the answer"
        );
    }
    host.applied();
    assert!(host.reply(saving).is_some(), "{who}");
    let items = host.items(page);
    assert_eq!(items.len(), 1, "{who}: confirmed, and said once");
    assert_eq!(
        (
            says(&items[0]),
            items[0].block,
            items[0].pending,
            items[0].followed
        ),
        (all("Tk B."), 42, false, true),
        "{who}"
    );

    // THE TRANSACTION'S ANSWER comes before the block's event: confirmed
    // at the answer, in every place; the event of it then says nothing new.
    host.hold_transactions = false;
    let saving = save(&mut host, Some(("Tk C.", "after")), None);
    assert!(host.reply(saving).is_some(), "{who}");
    let items = host.items(page);
    assert_eq!(
        items
            .iter()
            .map(|item| (says(item), item.pending))
            .collect::<Vec<_>>(),
        vec![(all("Tk C."), true), (all("Tk C."), false)],
        "{who}: not yet confirmed, then confirmed"
    );
    host.block(
        43,
        vec![changed(user, Some(("Tk C.", "after")), None, None)],
    );
    assert!(
        host.items(page).is_empty(),
        "{who}: the event of a change that is confirmed says nothing"
    );
    // While followed, nothing was read because of any of it.
    assert_eq!(host.reads.len(), 1, "{who}: {:?}", host.reads);
}

/// The whole round on the account's OWN PAGE (`me`, and nothing else of
/// the account selected). This is the round the audit asked about: is the
/// change counted twice, or shown stale, between the block's events and
/// the transaction's answer. It is neither, for an account whose name is
/// hashed as for one whose name reads back, and was neither before the
/// change this file came with: what the answer confirms and what `me`
/// reads were held under the same text (the name). The fault this
/// catches: the two held apart (the answer's under one key, `me`'s under
/// another), so that a confirmed change shows the old words again.
#[test]
fn the_whole_round_of_an_accounts_own_change_on_its_own_page() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |user| {
        the_whole_round(user, user, ME, "{}", &|data| {
            vec![data["me"]["displayName"].clone()]
        });
    });
}

/// The same round where the account's profile is ALSO asked for as
/// anybody's is (by its name; by the text of its number).
///
/// The fault this catches (gofractally/psibase#2718, `query.rs` `held`):
/// whether the account asked about is the signed-in one decided by
/// comparing its TEXT (the text of its number) with the NAME signed in
/// with. An account whose name is hashed, asked about as anybody's is,
/// was shown its OLD words while its own change waited; after the
/// transaction's answer it was still shown the old (what the answer
/// confirmed was held under the name, the profile asked about under the
/// number) until the block's event came, which then said the change a
/// second time.
#[test]
fn the_whole_round_where_the_accounts_profile_is_asked_for_as_anybodys() {
    the_names_are_what_the_tests_take_them_for();
    each(readers(), |(user, asked)| {
        let who = format!("{user} asked about as {asked}");
        the_whole_round(
            &who,
            user,
            OWN,
            &json!({ "account": asked }).to_string(),
            &|data| {
                vec![
                    data["me"]["displayName"].clone(),
                    data["profile"]["displayName"].clone(),
                ]
            },
        );
    });
}

/// The fault this catches (`picture.rs` `fold`, with `confirm`): the
/// events of the account's own block not put into what is held of it
/// (they name the number; it was held under the name), so that a change
/// of the same account made elsewhere, LATER in the block of the
/// account's own change, was put back to the account's own when the
/// transaction's answer came.
#[test]
fn a_change_made_elsewhere_later_in_the_block_of_the_accounts_own_stands() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |user| {
        let mut host = Host::start_as(user);
        host.node_has(user, "Tk", "before");
        let me = Prepared::new(ME);
        let page = host.open("profiles", VIEW, me.request("{}"));
        let mine = host.item(page);
        assert_eq!(
            me.read(&mine.answer)["data"]["me"]["account"],
            user,
            "{user}: the user is said by the name signed in with"
        );
        host.hold_transactions = true;
        save(&mut host, Some(("Tk D.", "after")), None);
        host.block(
            42,
            vec![
                changed(user, Some(("Tk D.", "after")), None, None),
                changed(user, Some(("Tk E.", "elsewhere")), None, None),
            ],
        );
        host.applied();
        let last = host.items(page).pop().expect("confirmed");
        assert_eq!(
            (
                me.read(&last.answer)["data"]["me"]["displayName"].clone(),
                last.pending
            ),
            (json!("Tk E."), false),
            "{user}"
        );
    });
}

/// The fault this catches (the same comparison, at `query.rs`
/// `provider_held`): the provider an account named a moment ago not shown
/// where its provider is asked for as anybody's is, because the account
/// asked about (the text of its number) was not taken for the signed-in
/// one (its name).
#[test]
fn an_account_reads_the_provider_it_just_named_as_its_own() {
    the_names_are_what_the_tests_take_them_for();
    each(readers(), |(user, asked)| {
        let who = format!("{user} asked about as {asked}");
        let mut host = Host::start_as(user);
        host.node_has(user, "Tk", "");
        let own = Prepared::new(OWN_PROVIDER);
        let page = host.open(
            "profiles",
            VIEW,
            own.request(&json!({ "account": asked }).to_string()),
        );
        let said = |item: &Live| -> (Value, Value) {
            let data = own.read(&item.answer)["data"].clone();
            (data["me"]["provider"].clone(), data["provider"].clone())
        };
        let both = |origin: &str| (json!(origin), json!(origin));
        assert_eq!(said(&host.item(page)), both(""), "{who}");
        // The press: at once, as not yet confirmed, in both.
        host.hold_transactions = true;
        let saving = save(&mut host, None, Some("https://node.example"));
        let item = host.item(page);
        assert_eq!(
            (said(&item), item.pending),
            (both("https://node.example"), true),
            "{who}: at the press"
        );
        // The answer, then the block's event of it: confirmed once.
        host.applied();
        assert!(host.reply(saving).is_some(), "{who}");
        let item = host.item(page);
        assert_eq!(
            (said(&item), item.pending),
            (both("https://node.example"), false),
            "{who}: confirmed"
        );
        host.block(
            42,
            vec![changed(user, None, None, Some("https://node.example"))],
        );
        assert!(host.items(page).is_empty(), "{who}: said once");
    });
}

/// The fault this catches (`picture.rs` `fold`, with `query.rs` `me`): the
/// service's event names the account by its NUMBER, and what the plugin
/// held of the signed-in account was held under its NAME. A change an
/// account whose name is hashed made elsewhere (its terminal, another
/// device) never reached its own page: the event was "of an account that
/// is not held".
#[test]
fn a_change_an_account_made_elsewhere_reaches_its_own_page() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |user| {
        let mut host = Host::start_as(user);
        host.node_has(user, "Tk", "before");
        let me = Prepared::new(ME);
        let page = host.open("profiles", VIEW, me.request("{}"));
        let mine = |item: &Live| me.read(&item.answer)["data"]["me"].clone();
        assert_eq!(
            mine(&host.item(page)),
            json!({"account": user, "displayName": "Tk", "bio": "before", "picture": "", "pictureBlock": 0, "provider": ""}),
            "{user}"
        );
        // The same account, elsewhere: new words in block 45, a picture in
        // 46, a provider in 47. Each is said, and nothing is read.
        host.block(
            45,
            vec![changed(user, Some(("Tk B.", "after")), None, None)],
        );
        let item = host.item(page);
        assert_eq!((item.block, item.pending), (45, false), "{user}");
        assert_eq!(
            (
                mine(&item)["displayName"].clone(),
                mine(&item)["bio"].clone()
            ),
            (json!("Tk B."), json!("after")),
            "{user}"
        );
        host.block(46, vec![changed(user, None, Some(true), None)]);
        let item = host.item(page);
        assert_eq!(
            (
                mine(&item)["picture"].clone(),
                mine(&item)["pictureBlock"].clone()
            ),
            (json!(format!("/avatar/{}", written(user))), json!(46)),
            "{user}: the picture is where the service serves it"
        );
        host.block(
            47,
            vec![changed(user, None, None, Some("https://node.example"))],
        );
        assert_eq!(
            mine(&host.item(page))["provider"],
            "https://node.example",
            "{user}"
        );
        assert_eq!(host.reads.len(), 1, "{user}: {:?}", host.reads);
    });
}

/// The fault this catches (`picture.rs` `confirm`): the picture an
/// account just set said to be at `/avatar/<the name signed in with>`.
/// The service serves an account's picture at the text of its NUMBER,
/// which for an account whose name is hashed is another address: its page
/// asked for a picture that is not there. And, held under the name, the
/// picture did not show on the account's profile as anybody asks for it.
#[test]
fn the_picture_an_account_just_set_is_where_the_service_serves_it() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |user| {
        let at = format!("/avatar/{}", written(user));
        let mut host = Host::start_as(user);
        host.node_has(user, "Tk", "");
        let me = Prepared::new(ME);
        let page = host.open("profiles", VIEW, me.request("{}"));
        host.item(page);
        assert_eq!(profile(&mut host, user).unwrap().avatar, "", "{user}");
        let reads = host.reads.len();
        let set = host.ask(
            "profiles",
            VIEW,
            "set_picture",
            psio::to_pssz(&(b"hello".to_vec(), "image/png".to_string())),
        );
        assert_eq!(set.method, OK, "{user}");
        let applied = host.node.block;
        let last = host.items(page).pop().expect("confirmed");
        let mine = me.read(&last.answer)["data"]["me"].clone();
        assert_eq!(
            (
                mine["picture"].clone(),
                mine["pictureBlock"].clone(),
                last.pending
            ),
            (json!(at), json!(applied), false),
            "{user}"
        );
        // The same on the account's profile as anybody asks for it, and
        // nothing was read to learn of it.
        assert_eq!(profile(&mut host, user).unwrap().avatar, at, "{user}");
        assert_eq!(host.reads.len(), reads, "{user}: {:?}", host.reads);
        // The block's event of it says the same picture: nothing new.
        host.block(applied, vec![changed(user, None, Some(true), None)]);
        assert!(host.items(page).is_empty(), "{user}: said once");
    });
}

/// The fault this catches (`lib.rs` `profiles`, the call): the profiles a
/// call asks for held under the TEXTS they were asked by. An account whose
/// name is hashed, asked for by its name, was held where no event of the
/// service reaches it (an event names the number): while the service's
/// events are followed the call went on answering what it first read.
#[test]
fn the_profiles_a_call_asks_for_by_name_follow_the_services_events() {
    the_names_are_what_the_tests_take_them_for();
    let mut host = Host::start_as("alice");
    host.node_has("alice", "Alice", "");
    host.node_has(HASHED, "Tk", "before");
    host.node_has(READABLE, "Ta", "before");
    host.follow_me();
    let asked = vec![
        HASHED.to_string(),
        "Not A Name".to_string(),
        READABLE.to_string(),
        written(OTHER_HASHED),
    ];
    let call = |host: &mut Host| -> Vec<(String, String, String)> {
        let all: Vec<Profile> = psio::from_pssz(
            &host
                .view("profiles", psio::to_pssz(&(asked.clone(),)))
                .unwrap(),
        )
        .unwrap();
        all.into_iter()
            .map(|p| (p.account, p.display_name, p.bio))
            .collect()
    };
    let row = |account: &str, name: &str, bio: &str| {
        (account.to_string(), name.to_string(), bio.to_string())
    };
    // One entry for each, in the order asked, each under the text it was
    // asked by; what is no account, and an account with no profile, empty.
    assert_eq!(
        call(&mut host),
        vec![
            row(HASHED, "Tk", "before"),
            row("Not A Name", "", ""),
            row(READABLE, "Ta", "before"),
            row(&written(OTHER_HASHED), "", ""),
        ]
    );
    let reads = host.reads.len();
    // The three accounts change, each in its own terminal.
    host.block(
        45,
        vec![
            changed(HASHED, Some(("Tk B.", "after")), None, None),
            changed(READABLE, Some(("Ta B.", "after")), None, None),
            changed(OTHER_HASHED, Some(("Mh", "new here")), None, None),
        ],
    );
    assert_eq!(
        call(&mut host),
        vec![
            row(HASHED, "Tk B.", "after"),
            row("Not A Name", "", ""),
            row(READABLE, "Ta B.", "after"),
            row(&written(OTHER_HASHED), "Mh", "new here"),
        ]
    );
    assert_eq!(
        host.reads.len(),
        reads,
        "answered from what is held: {:?}",
        host.reads
    );
}

/// The faults this catches: the account left out of a comparison (every
/// profile, or every provider, is the signed-in account's own, and shows
/// its unconfirmed change); every account whose name is hashed taken for
/// every other; another account's event put into what is held of the
/// signed-in one.
#[test]
fn another_accounts_change_and_profile_are_not_the_signed_in_accounts_own() {
    the_names_are_what_the_tests_take_them_for();
    each(
        [
            (HASHED, OTHER_HASHED, READABLE),
            (READABLE, HASHED, OTHER_HASHED),
        ],
        |(user, a, b)| {
            let mut host = Host::start_as(user);
            host.node_has(user, "Me", "");
            host.node_has(a, "A", "");
            host.node_has(b, "B", "");
            host.node
                .providers
                .insert(written(a), "https://a.example".to_string());
            let others = Prepared::new(OTHERS);
            let page = host.open(
                "profiles",
                VIEW,
                others.request(&json!({ "a": a, "b": b }).to_string()),
            );
            let said = |item: &Live| others.read(&item.answer)["data"].clone();
            let first = said(&host.item(page));
            assert_eq!(
                first,
                json!({
                    "me": {"displayName": "Me", "provider": "", "picture": ""},
                    "a": {"displayName": "A", "picture": ""}, "b": {"displayName": "B", "picture": ""},
                    "pa": "https://a.example", "pb": ""
                }),
                "{user}"
            );
            // The signed-in account's own change, not yet confirmed: its own
            // words and provider, and nobody else's.
            host.hold_transactions = true;
            let saving = save(&mut host, Some(("Me B.", "")), Some("https://mine.example"));
            let item = host.item(page);
            assert!(item.pending, "{user}");
            let mut expected = first.clone();
            expected["me"]["displayName"] = json!("Me B.");
            expected["me"]["provider"] = json!("https://mine.example");
            assert_eq!(said(&item), expected, "{user}: at the press");
            host.applied();
            assert!(host.reply(saving).is_some(), "{user}");
            let last = host.items(page).pop().expect("confirmed");
            assert_eq!(
                (said(&last), last.pending),
                (expected.clone(), false),
                "{user}"
            );
            // The two others change: theirs is said as theirs, and what is
            // said of the signed-in account stays.
            host.block(
                host.node.block + 1,
                vec![
                    changed(a, Some(("A2", "")), Some(true), Some("https://a2.example")),
                    changed(b, Some(("B2", "")), Some(true), Some("https://b2.example")),
                ],
            );
            let last = host.items(page).pop().expect("the others changed");
            expected["a"] =
                json!({"displayName": "A2", "picture": format!("/avatar/{}", written(a))});
            expected["b"] =
                json!({"displayName": "B2", "picture": format!("/avatar/{}", written(b))});
            expected["pa"] = json!("https://a2.example");
            expected["pb"] = json!("https://b2.example");
            assert_eq!(said(&last), expected, "{user}");
        },
    );
}

// ------------------------------------------- an app whose name is hashed

/// The profiles of some accounts, and whether the asking app may read them.
const PEOPLE: &str = "query($accounts: [String!]!) { permission(what: \"profiles\") { state since } profiles(accounts: $accounts) { displayName } }";
/// What the user decided about apps, as Profiles' own view lists it.
const DECISIONS: &str = "{ permissions { app } declined { app } requests { id app } }";

fn named(text: &str) -> Vec<u8> {
    psio::to_pssz(&(text.to_string(),))
}

/// Whether the plugin keeps a row of `table` under `key`.
fn keeps(host: &Host, table: &str, key: &str) -> bool {
    host.store
        .get(table, &psio::to_key(&key.to_string()))
        .unwrap()
        .is_some()
}

/// What the plugin of `app` is answered when it asks for bob's display
/// name: the name, or the refusal's words.
fn bob_as_read_by(host: &mut Host, app: &str) -> Result<String, String> {
    host.call_on(app, app, "profile", named("bob"))
        .map(|bytes| {
            psio::from_pssz::<Option<Profile>>(&bytes)
                .unwrap()
                .map(|profile| profile.display_name)
                .unwrap_or_default()
        })
}

/// The request a refusal names (`needs-user: <service> <id>: ...`).
fn request_of(refusal: &str) -> String {
    assert!(refusal.starts_with("needs-user: "), "{refusal}");
    refusal
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string()
}

/// What Profiles' own view lists of the user's decisions.
fn listed(host: &mut Host) -> Value {
    let decisions = Prepared::new(DECISIONS);
    let page = host.open("profiles", VIEW, decisions.request("{}"));
    decisions.read(&host.item(page).answer)["data"].clone()
}

/// The fault this catches (`lib.rs` `allowed`, with `grant`): the
/// permission that `grant` keeps under the text of the app's NUMBER looked
/// for under the NAME the broker gives. An app whose name is hashed, let
/// read in Profiles' own view, was not found when it asked: the user was
/// asked about it again.
#[test]
fn an_app_let_read_in_profiles_own_view_is_found_when_it_asks() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |app| {
        let mut host = Host::start();
        host.node_has("bob", "Bob", "");
        host.view("grant", named(app)).unwrap();
        // (Kept under the text of the app's number, as it always was.)
        assert!(keeps(&host, "Permission", &written(app)), "{app}");
        assert_eq!(
            bob_as_read_by(&mut host, app),
            Ok("Bob".to_string()),
            "{app}"
        );
        // The user was asked nothing, and nothing was written down of a
        // question.
        assert_eq!(host.other, Vec::<String>::new(), "{app}");
        assert_eq!(
            (host.store.len("Asked"), host.store.len("Raised")),
            (0, 0),
            "{app}"
        );
        // Taken back, by the name: the row is gone, and the app is asked
        // about again.
        host.view("revoke", named(app)).unwrap();
        assert!(!keeps(&host, "Permission", &written(app)), "{app}");
        let refused = bob_as_read_by(&mut host, app).expect_err("taken back");
        assert!(refused.starts_with("needs-user: "), "{app}: {refused}");
    });
}

/// The fault this catches (`lib.rs` `answer_request`, with `grant`): the
/// user's NO kept under the app's NAME, as the broker named it, and a yes
/// given in Profiles' own view under the text of the NUMBER: two rows for
/// one app whose name is hashed. A no the user changed to yes where it is
/// listed stayed a no.
#[test]
fn a_no_changed_to_yes_where_it_is_listed_lets_the_app_read() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |app| {
        let mut host = Host::start();
        host.node_has("bob", "Bob", "");
        // The app asks, and the user says no.
        let asked = bob_as_read_by(&mut host, app).expect_err("the user has not said");
        host.view(
            "answer_request",
            psio::to_pssz(&(request_of(&asked), false)),
        )
        .unwrap();
        let refused = bob_as_read_by(&mut host, app).expect_err("the user said no");
        assert!(refused.starts_with("declined: "), "{app}: {refused}");
        // The no is listed, once; the user changes it to yes there.
        let nos = listed(&mut host)["declined"].clone();
        assert_eq!(nos.as_array().map(Vec::len), Some(1), "{app}: {nos}");
        let app_listed = nos[0]["app"].as_str().unwrap().to_string();
        host.view("grant", named(&app_listed)).unwrap();
        assert_eq!(
            bob_as_read_by(&mut host, app),
            Ok("Bob".to_string()),
            "{app}"
        );
        // One decision about the app is kept: the yes.
        let now = listed(&mut host);
        assert_eq!(
            (
                now["permissions"].as_array().map(Vec::len),
                now["declined"].as_array().map(Vec::len)
            ),
            (Some(1), Some(0)),
            "{app}: {now}"
        );
        assert_eq!(
            (host.store.len("Permission"), host.store.len("Declined")),
            (1, 0),
            "{app}"
        );
    });
}

/// The fault this catches (`lib.rs` `answer_request`): a yes given to a
/// request kept under the app's NAME and a taking back in Profiles' own
/// view looking under the text of the NUMBER (or the other way about), so
/// that for an app whose name is hashed the one does not undo the other.
#[test]
fn a_yes_given_to_a_request_is_kept_where_every_other_decision_is() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |app| {
        let mut host = Host::start();
        host.node_has("bob", "Bob", "");
        let asked = bob_as_read_by(&mut host, app).expect_err("the user has not said");
        // (The request names the app as the broker did: its name.)
        assert_eq!(listed(&mut host)["requests"][0]["app"], app, "{app}");
        host.view("answer_request", psio::to_pssz(&(request_of(&asked), true)))
            .unwrap();
        assert!(keeps(&host, "Permission", &written(app)), "{app}");
        assert_eq!(
            bob_as_read_by(&mut host, app),
            Ok("Bob".to_string()),
            "{app}"
        );
        // Taken back by the text it is listed under, and by the name.
        let app_listed = listed(&mut host)["permissions"][0]["app"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(app_listed, written(app), "{app}");
        host.view("revoke", named(&app_listed)).unwrap();
        assert_eq!(host.store.len("Permission"), 0, "{app}");
        assert!(bob_as_read_by(&mut host, app).is_err(), "{app}");
    });
}

/// The fault this catches (`query.rs` `decided`): what the user decided
/// about the asking app found by comparing the text a row is kept under
/// with the NAME the broker gives. An app whose name is hashed, let read,
/// was told on its own page that it has no permission.
#[test]
fn an_app_let_read_is_told_so_on_its_own_page() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |app| {
        let mut host = Host::start();
        host.node_has("bob", "Bob", "");
        let people = Prepared::new(PEOPLE);
        let values = json!({ "accounts": ["bob"] }).to_string();
        let said = |host: &mut Host| {
            let page = host.open(app, app, people.request(&values));
            let answer = people.read(&host.item(page).answer);
            (
                answer["data"]["permission"]["state"].clone(),
                answer["data"]["profiles"][0]["displayName"].clone(),
            )
        };
        // The user said no: its page is told so.
        let asked = bob_as_read_by(&mut host, app).expect_err("the user has not said");
        assert_eq!(said(&mut host), (json!("asked"), Value::Null), "{app}");
        host.view(
            "answer_request",
            psio::to_pssz(&(request_of(&asked), false)),
        )
        .unwrap();
        assert_eq!(said(&mut host), (json!("declined"), Value::Null), "{app}");
        // The user lets it read: its page is told so, and reads.
        host.view("grant", named(app)).unwrap();
        assert_eq!(said(&mut host), (json!("granted"), json!("Bob")), "{app}");
    });
}

/// The fault this catches (`lib.rs` `grant`): the requests of the app that
/// waited looked for by comparing the NAME a request has with the text of
/// the NUMBER the yes is kept under. An app whose name is hashed, let read
/// in Profiles' own view while its request waited, stayed on the list of
/// requests to decide.
#[test]
fn a_yes_in_profiles_own_view_ends_the_request_of_the_app_that_waited() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |app| {
        let mut host = Host::start();
        host.node_has("bob", "Bob", "");
        bob_as_read_by(&mut host, app).expect_err("the user has not said");
        let waits = listed(&mut host)["requests"].clone();
        assert_eq!(waits.as_array().map(Vec::len), Some(1), "{app}: {waits}");
        host.view("grant", named(app)).unwrap();
        // Off the list the user reads, and off the record.
        assert_eq!(listed(&mut host)["requests"], json!([]), "{app}");
        assert_eq!(host.store.len("Asked"), 0, "{app}");
    });
}

/// The faults this catches (`lib.rs` `request_of`): the request of an app
/// that is on record (it names the app as the broker did) looked for under
/// another text of the app than the one it is kept by, in what the plugin
/// holds or in its rows. An app whose name is hashed got a new request
/// each time it asked, or had the rows read again each time.
#[test]
fn a_request_on_record_is_the_apps_own_each_time_it_asks() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |app| {
        let mut host = Host::start();
        host.node_has("bob", "Bob", "");
        // Written down before this program started.
        let waiting = Asked {
            id: "ab".to_string(),
            app: app.to_string(),
            origin: app.to_string(),
            what: "profiles".to_string(),
            account: String::new(),
            asked_at: 7,
            why: None,
        };
        assert!(host
            .store
            .apply(&[Write {
                table: "Asked".to_string(),
                key: psio::to_key(&waiting.id),
                value: Some(psio::to_pssz(&waiting)),
                check: false,
                expect: None,
            }])
            .unwrap());
        let first = bob_as_read_by(&mut host, app).expect_err("the user has not said");
        assert_eq!(request_of(&first), "ab", "{app}");
        // Found in the rows once; after that it is held.
        assert_eq!(host.ranged("Asked"), 1, "{app}");
        let second = bob_as_read_by(&mut host, app).expect_err("the user has not said");
        assert_eq!(request_of(&second), "ab", "{app}");
        assert_eq!(
            (host.ranged("Asked"), host.store.len("Asked")),
            (0, 1),
            "{app}"
        );
    });
}

/// The fault this catches (`lib.rs` `ask_again`, with `answer_request`
/// and `raises`): a no, or what is kept of the question, looked for under
/// another text of the app than the one it is kept under. A no to an app
/// whose name is hashed could not be taken back.
#[test]
fn a_no_taken_back_puts_the_app_to_the_user_again() {
    the_names_are_what_the_tests_take_them_for();
    each(
        [
            (HASHED, true),
            (HASHED, false),
            (READABLE, true),
            (READABLE, false),
        ],
        |(app, by_name)| {
            let mut host = Host::start();
            host.node_has("bob", "Bob", "");
            let asked = bob_as_read_by(&mut host, app).expect_err("the user has not said");
            host.view(
                "answer_request",
                psio::to_pssz(&(request_of(&asked), false)),
            )
            .unwrap();
            // Decided: nothing is kept of the question.
            assert_eq!(
                (host.store.len("Asked"), host.store.len("Raised")),
                (0, 0),
                "{app}"
            );
            assert!(keeps(&host, "Declined", &written(app)), "{app}");
            // Taken back, by the name or by the text the no is listed under.
            let app_listed = listed(&mut host)["declined"][0]["app"]
                .as_str()
                .unwrap()
                .to_string();
            assert_eq!(app_listed, written(app), "{app}");
            let text = if by_name { app } else { &app_listed };
            host.view("ask_again", named(text)).unwrap();
            assert_eq!(host.store.len("Declined"), 0, "{app} by {text}");
            assert_eq!(listed(&mut host)["declined"], json!([]), "{app} by {text}");
            let refused = bob_as_read_by(&mut host, app).expect_err("to be decided again");
            assert!(
                refused.starts_with("needs-user: "),
                "{app} by {text}: {refused}"
            );
        },
    );
}

/// The faults this catches: the app left out of a lookup (a permission
/// given to one app lets every app read); every app whose name is hashed
/// taken for every other; a no to one app kept for another; a request of
/// one app taken for another's.
#[test]
fn what_the_user_decided_about_one_app_is_not_decided_about_another() {
    the_names_are_what_the_tests_take_them_for();
    each(
        [
            (HASHED, OTHER_HASHED, READABLE),
            (READABLE, HASHED, OTHER_HASHED),
        ],
        |(app, a, b)| {
            let mut host = Host::start();
            host.node_has("bob", "Bob", "");
            let people = Prepared::new(PEOPLE);
            let values = json!({ "accounts": ["bob"] }).to_string();
            host.view("grant", named(app)).unwrap();
            // Not let read by the other's permission: its page is told it
            // has none.
            for other in [a, b] {
                let page = host.open(other, other, people.request(&values));
                let answer = people.read(&host.item(page).answer);
                assert_eq!(
                    answer["data"]["permission"]["state"], "none",
                    "{other} beside {app}: {answer}"
                );
            }
            // The user is to decide about it. Its request, that waits, is
            // its own: the other's page is not told that it asked, and the
            // other's request is another.
            let asked = bob_as_read_by(&mut host, a).expect_err("not let read");
            assert!(asked.starts_with("needs-user: "), "{a}: {asked}");
            let page = host.open(b, b, people.request(&values));
            let answer = people.read(&host.item(page).answer);
            assert_eq!(
                answer["data"]["permission"]["state"], "none",
                "{b} beside the request of {a}: {answer}"
            );
            let asked_b = bob_as_read_by(&mut host, b).expect_err("not let read");
            assert_ne!(request_of(&asked_b), request_of(&asked), "{b} beside {a}");
            // A no to one of them is that one's: the other is still to be
            // decided.
            host.view(
                "answer_request",
                psio::to_pssz(&(request_of(&asked), false)),
            )
            .unwrap();
            let refused = bob_as_read_by(&mut host, b).expect_err("not let read");
            assert!(refused.starts_with("needs-user: "), "{b}: {refused}");
            let refused = bob_as_read_by(&mut host, a).expect_err("the user said no");
            assert!(refused.starts_with("declined: "), "{a}: {refused}");
        },
    );
}
