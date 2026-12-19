//! An app's one published key, first contact, and the account's first
//! keys at its creation, on a test chain.

#![cfg(test)]

use crate::tables::*;
use crate::tests::{answer, ask_through, hex, people, refusal, unhex, why, Outcome, KEY_ROOTS};
use crate::*;
use psibase::*;
use psibase_app_keys::{public_key, Master};

const CHAIN: [u8; 32] = [7; 32];
const NOTES: AccountNumber = account!("notes-x");
const CHAT: AccountNumber = account!("chat");

/// The master a vault makes for `account` from the passkey's secret `p`.
fn master(p: u8, account: AccountNumber) -> Master {
    Master::derive(&[p; 32], &CHAIN, account.value, 0).unwrap()
}

/// The first-contact key `account`'s vault makes from `p`.
pub(crate) fn first(p: u8, account: AccountNumber) -> Vec<u8> {
    master(p, account)
        .first_contact()
        .unwrap()
        .public()
        .unwrap()
        .encode()
        .to_vec()
}

/// `account`'s plain key in `app`, as its vault makes it from `p`.
pub(crate) fn plain(p: u8, account: AccountNumber, app: AccountNumber) -> Vec<u8> {
    let secret = master(p, account)
        .extension(app.value)
        .unwrap()
        .plain("enc")
        .unwrap();
    public_key(&secret).unwrap().to_vec()
}

/// `account`'s extended key in `app`.
pub(crate) fn extended(p: u8, account: AccountNumber, app: AccountNumber) -> Vec<u8> {
    let key = master(p, account)
        .extension(app.value)
        .unwrap()
        .extended("enc")
        .unwrap();
    key.public().unwrap().encode().to_vec()
}

fn account_row(chain: &Chain, account: AccountNumber) -> Option<Account> {
    chain
        .open::<Account, AccountTable>()
        .get_index_pk()
        .get(&account)
}

fn account_rows(chain: &Chain) -> Vec<Account> {
    chain
        .open::<Account, AccountTable>()
        .get_index_pk()
        .iter()
        .collect()
}

fn key_row(chain: &Chain, account: AccountNumber, app: AccountNumber) -> Option<AppKey> {
    chain
        .open::<AppKey, AppKeyTable>()
        .get_index_pk()
        .get(&(account, app))
}

fn key_rows(chain: &Chain) -> Vec<AppKey> {
    chain
        .open::<AppKey, AppKeyTable>()
        .get_index_pk()
        .iter()
        .collect()
}

pub(crate) fn init(first_contact: Vec<u8>) -> InitKeys {
    InitKeys {
        suite: APP_KEYS_SUITE,
        first_contact,
        statement: None,
    }
}

// ---------------------------------------------------------- publishAccount

#[psibase::test_case(packages("KeyRoots"))]
fn an_account_publishes_its_first_contact_key_once_and_a_second_publication_does_nothing_and_does_not_abort(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    assert_eq!(account_row(&chain, alice), None);
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    let row = Account {
        account: alice,
        version: 1,
        suite: 2,
        first_contact: first(1, alice),
        statement: None,
    };
    assert_eq!(account_row(&chain, alice), Some(row.clone()));
    // THE SAME KEY AGAIN (another device of the same passkey lost the race): it succeeds and changes nothing.
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(row.clone()));
    // ANOTHER KEY (another passkey's device): it succeeds too, and the row is the first one's still.
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(2, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(row));
    // The action has no field for an account: what bob sends is bob's row, whatever key it is.
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    assert_eq!(
        account_rows(&chain)
            .iter()
            .map(|row| row.account)
            .collect::<Vec<_>>(),
        vec![alice, bob]
    );
    assert_eq!(
        account_row(&chain, alice).unwrap().first_contact,
        first(1, alice)
    );
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn a_first_contact_key_is_65_bytes_with_a_point_first_and_the_suite_is_2(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    let good = first(1, alice);
    let publish = |suite: u8, key: Vec<u8>| {
        why(Wrapper::push_from(&chain, alice)
            .publishAccount(suite, key)
            .get())
    };
    for suite in [0, 1, 3, 255] {
        assert!(
            publish(suite, good.clone()).contains(UNKNOWN_SUITE),
            "suite {suite}"
        );
    }
    let mut no_point = good.clone();
    no_point[..33].copy_from_slice(&[0; 33]);
    let mut off_curve = vec![0u8; 65];
    off_curve[0] = 2;
    off_curve[32] = 5;
    for bad in [
        vec![],
        good[..64].to_vec(),
        [good.clone(), vec![0]].concat(),
        good[..33].to_vec(),
        no_point,
        off_curve,
    ] {
        assert!(
            publish(APP_KEYS_SUITE, bad.clone()).contains(NOT_FIRST_CONTACT),
            "{}",
            hex(&bad)
        );
    }
    assert_eq!(account_rows(&chain), vec![]);
    Ok(())
}

// ------------------------------------------------------------- initAccount

/// The record and the action's arguments, byte for byte, as `auth-sig` packs them: the first case of
/// `rust/psibase_app_keys/vectors/app-keys.json` (chain `08..08`, `alice`).
/// A statement key: 33 bytes, a point. (Nothing makes one from a passkey yet; any point serves the service's rule.)
pub(crate) fn statement(p: u8, account: AccountNumber) -> Vec<u8> {
    plain(p, account, account!("statement"))
}

/// THE ONE WRITE TO A ROW THAT IS THERE: the account fills its row's EMPTY statement key, once.
#[psibase::test_case(packages("KeyRoots"))]
fn an_account_fills_its_rows_empty_statement_key_once_and_it_is_never_replaced(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    // No row: there is nothing to fill, and no row is made by this.
    let refused = why(Wrapper::push_from(&chain, alice)
        .publishStatement(statement(1, alice))
        .get());
    assert!(refused.contains(NO_ACCOUNT_ROW), "{refused}");
    assert_eq!(account_rows(&chain), vec![]);

    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, bob))
        .get()?;
    let without = Account {
        account: alice,
        version: 1,
        suite: 2,
        first_contact: first(1, alice),
        statement: None,
    };
    // A ROW WITHOUT ONE READS FINE, in the table and in the query.
    assert_eq!(account_row(&chain, alice), Some(without.clone()));
    let said = |name: &str| {
        answer(&chain, carol, &format!("query {{ account(account: \"{name}\") {{ state version firstContact statement }} }}"))["account"].clone()
    };
    assert_eq!(
        (
            said("alice")["state"].as_str(),
            said("alice")["statement"].as_str()
        ),
        (Some("first-contact"), Some(""))
    );

    // NOT A KEY: refused, and the row is as it was.
    for bad in [
        vec![],
        vec![2; 32],
        vec![2; 34],
        vec![4; 33],
        first(1, alice),
        [vec![2u8], vec![0xff; 32]].concat(),
    ] {
        let refused = why(Wrapper::push_from(&chain, alice)
            .publishStatement(bad.clone())
            .get());
        assert!(
            refused.contains(NOT_A_STATEMENT_KEY),
            "{}: {refused}",
            hex(&bad)
        );
    }
    assert_eq!(account_row(&chain, alice), Some(without.clone()));

    // ANOTHER ACCOUNT cannot fill alice's: the action has no field for an account, and what bob sends is bob's.
    Wrapper::push_from(&chain, bob)
        .publishStatement(statement(9, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(without.clone()));
    assert_eq!(
        account_row(&chain, bob).unwrap().statement,
        Some(statement(9, alice))
    );
    // Nor auth-sig, whose one action never touches a row that is there.
    let refused = why(Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(
            alice,
            InitKeys {
                statement: Some(statement(9, alice)),
                ..init(first(1, alice))
            },
        )
        .get());
    assert!(refused.contains(HAS_KEYS), "{refused}");
    assert_eq!(account_row(&chain, alice), Some(without.clone()));

    // EMPTY: FILLED, and nothing else of the row changes.
    Wrapper::push_from(&chain, alice)
        .publishStatement(statement(1, alice))
        .get()?;
    let filled = Account {
        statement: Some(statement(1, alice)),
        ..without.clone()
    };
    assert_eq!(account_row(&chain, alice), Some(filled.clone()));
    assert_eq!(
        unhex(said("alice")["statement"].as_str().unwrap()),
        statement(1, alice)
    );
    assert_eq!(
        unhex(said("alice")["firstContact"].as_str().unwrap()),
        first(1, alice)
    );

    // A SECOND FILL, with the same key or another: it succeeds (it may ride a person's transaction) and
    // REPLACES NOTHING.
    for again in [statement(1, alice), statement(2, alice)] {
        Wrapper::push_from(&chain, alice)
            .publishStatement(again)
            .get()?;
        assert_eq!(account_row(&chain, alice), Some(filled.clone()));
    }
    // Nor does a publication of the account's key over it change the row.
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(2, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(filled.clone()));

    // THE ROW REMOVED AND PUBLISHED AGAIN (with this first-contact key or another) HAS THE STATEMENT KEY IT HAD:
    // removing a first-contact key replaces no statement key, and a fill over it still does nothing.
    Wrapper::push_from(&chain, alice).removeAccount().get()?;
    assert_eq!(account_row(&chain, alice), None);
    let refused = why(Wrapper::push_from(&chain, alice)
        .publishStatement(statement(2, alice))
        .get());
    assert!(refused.contains(NO_ACCOUNT_ROW), "{refused}");
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(2, alice))
        .get()?;
    let again = Account {
        first_contact: first(2, alice),
        ..filled.clone()
    };
    assert_eq!(account_row(&chain, alice), Some(again.clone()));
    Wrapper::push_from(&chain, alice)
        .publishStatement(statement(2, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(again.clone()));
    // Removed twice: the same.
    Wrapper::push_from(&chain, alice).removeAccount().get()?;
    Wrapper::push_from(&chain, alice).removeAccount().get()?;
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(filled.clone()));
    // A row that had NO statement key when it was removed: the next row has none, and it is filled once then.
    Wrapper::push_from(&chain, bob).removeAccount().get()?;
    // (bob's had one, above: so his next row has it.)
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, bob))
        .get()?;
    assert_eq!(
        account_row(&chain, bob).unwrap().statement,
        Some(statement(9, alice))
    );

    // AN ACCOUNT THAT REMOVED ITS ROW IS NOT A NEW ACCOUNT: auth-sig cannot hand keys over for it, while it has
    // no row and after it has one again.
    Wrapper::push_from(&chain, alice).removeAccount().get()?;
    let refused = why(Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(
            alice,
            InitKeys {
                statement: Some(statement(9, alice)),
                ..init(first(3, alice))
            },
        )
        .get());
    assert!(refused.contains(HAD_KEYS), "{refused}");
    assert_eq!(account_row(&chain, alice), None);
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    assert_eq!(account_row(&chain, alice), Some(filled.clone()));
    let _ = without;

    // AT CREATION: auth-sig hands a statement key over with the first-contact key, or none; one that is not a
    // key aborts (and the creation with it).
    let refused = why(Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(
            carol,
            InitKeys {
                statement: Some(vec![2; 32]),
                ..init(first(1, carol))
            },
        )
        .get());
    assert!(refused.contains(NOT_A_STATEMENT_KEY), "{refused}");
    assert_eq!(account_row(&chain, carol), None);
    Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(
            carol,
            InitKeys {
                statement: Some(statement(1, carol)),
                ..init(first(1, carol))
            },
        )
        .get()?;
    assert_eq!(
        account_row(&chain, carol).unwrap().statement,
        Some(statement(1, carol))
    );
    // And that one is not replaced either.
    Wrapper::push_from(&chain, carol)
        .publishStatement(statement(2, carol))
        .get()?;
    assert_eq!(
        account_row(&chain, carol).unwrap().statement,
        Some(statement(1, carol))
    );
    Ok(())
}

const VECTOR_FIRST: &str = "026840be9b982cde3dceda17aca9cc4b263bb9ae71c3b5094cc0e3df583bcaf352fded1792427e1bcffd313f4851a4f5013a8f94f967d9f233b505f7b2dbba0881";

#[psibase::test_case(packages("KeyRoots"))]
fn the_init_keys_record_is_these_bytes_and_a_later_member_changes_none_of_them(
    chain: psibase::Chain,
) -> Outcome {
    let _ = &chain;
    let record = init(unhex(VECTOR_FIRST));
    let packed = psio::to_pssz(&record);
    assert_eq!(hex(&packed), format!("050000000205000000{VECTOR_FIRST}"));
    let alice = account!("alice");
    assert_eq!(alice.value, 655149500968468480);
    assert_eq!(
        hex(&psio::to_pssz(&(alice, record.clone()))),
        format!("0c00000000000000008f17090c000000050000000205000000{VECTOR_FIRST}")
    );
    // An optional argument that is not there is not packed at all: a caller that hands over no keys sends what it always sent.
    assert_eq!(
        hex(&psio::to_pssz(&(alice, None::<InitKeys>))),
        "0800000000000000008f1709"
    );
    assert_eq!(
        psio::to_pssz(&(alice, Some(record.clone()))),
        psio::to_pssz(&(alice, record.clone()))
    );

    // THE STATEMENT KEY is the last member and optional. WITHOUT ONE THE RECORD IS THE BYTES IT WAS BEFORE THE
    // MEMBER EXISTED (above), and what was written then reads as "none".
    /// The record as it was before it had the member.
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    struct Before {
        suite: u8,
        first_contact: Vec<u8>,
    }
    let before = Before {
        suite: 2,
        first_contact: unhex(VECTOR_FIRST),
    };
    assert_eq!(psio::to_pssz(&before), packed);
    assert_eq!(psio::from_pssz::<InitKeys>(&packed).unwrap(), record);
    let with = InitKeys {
        statement: Some(vec![2; 33]),
        ..record.clone()
    };
    assert_eq!(
        hex(&psio::to_pssz(&with)),
        "0900000002090000004a000000026840be9b982cde3dceda17aca9cc4b263bb9ae71c3b5094cc0e3df583bcaf352fded1792427e1bcffd313f4851a4f5013a8f94f967d9f233b505f7b2dbba088101020202020202020202020202020202020202020202020202020202020202020202"
    );
    assert_eq!(
        psio::from_pssz::<InitKeys>(&psio::to_pssz(&with)).unwrap(),
        with
    );
    assert_eq!(
        psio::from_pssz::<Before>(&psio::to_pssz(&with)).unwrap(),
        before
    );

    // THE ROW, the same: without a statement key it is the bytes of the row before the member existed, and
    // such a row reads as one with none.
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    struct RowBefore {
        account: AccountNumber,
        version: u32,
        suite: u8,
        first_contact: Vec<u8>,
    }
    let row = Account {
        account: alice,
        version: 1,
        suite: 2,
        first_contact: unhex(VECTOR_FIRST),
        statement: None,
    };
    let row_before = RowBefore {
        account: alice,
        version: 1,
        suite: 2,
        first_contact: unhex(VECTOR_FIRST),
    };
    assert_eq!(psio::to_pssz(&row), psio::to_pssz(&row_before));
    assert_eq!(
        hex(&psio::to_pssz(&row)),
        "1100000000000000008f1709010000000211000000026840be9b982cde3dceda17aca9cc4b263bb9ae71c3b5094cc0e3df583bcaf352fded1792427e1bcffd313f4851a4f5013a8f94f967d9f233b505f7b2dbba0881"
    );
    assert_eq!(
        psio::from_pssz::<Account>(&psio::to_pssz(&row_before)).unwrap(),
        row
    );
    let filled = Account {
        statement: Some(vec![2; 33]),
        ..row.clone()
    };
    assert_eq!(
        hex(&psio::to_pssz(&filled)),
        "1500000000000000008f170901000000021500000056000000026840be9b982cde3dceda17aca9cc4b263bb9ae71c3b5094cc0e3df583bcaf352fded1792427e1bcffd313f4851a4f5013a8f94f967d9f233b505f7b2dbba088101020202020202020202020202020202020202020202020202020202020202020202"
    );
    assert_eq!(
        psio::from_pssz::<RowBefore>(&psio::to_pssz(&filled)).unwrap(),
        row_before
    );
    // publishStatement's argument.
    assert_eq!(
        hex(&psio::to_pssz(&(vec![0x44u8; 33],))),
        "0400000004000000444444444444444444444444444444444444444444444444444444444444444444"
    );
    Ok(())
}

/// The same three texts are in the host's test of the check that lets these actions end a person's transaction
/// (`packages/user/Supervisor/ui/src/host/consent.test.ts`): what it compares is what this service reads.
#[psibase::test_case(packages("KeyRoots"))]
fn the_publish_actions_arguments_are_these_bytes(chain: psibase::Chain) -> Outcome {
    let _ = &chain;
    let shop = account!("shop");
    assert_eq!(
        hex(&psio::to_pssz(&(APP_KEYS_SUITE, vec![0x11u8; 65]))),
        format!("050000000205000000{}", "11".repeat(65))
    );
    assert_eq!(
        hex(&psio::to_pssz(&(shop, KIND_PLAIN, vec![0x22u8; 33]))),
        format!("0d000000000000000098062a010d000000{}", "22".repeat(33))
    );
    assert_eq!(
        hex(&psio::to_pssz(&(shop, KIND_EXTENDED, vec![0x33u8; 65]))),
        format!("0d000000000000000098062a020d000000{}", "33".repeat(65))
    );
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn only_auth_sig_hands_over_an_accounts_first_keys_and_only_where_it_has_none(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    // NOBODY BUT auth-sig: not the account for itself, not another account, not this service, not `accounts`.
    // (Nor `invite`, which this chain does not have: what counts is auth-sig's call inside its own `newAccount`.)
    for sender in [alice, bob, KEY_ROOTS, account!("accounts"), carol] {
        let refused = why(Wrapper::push_from(&chain, sender)
            .initAccount(alice, init(first(1, alice)))
            .get());
        assert!(refused.contains(ONLY_AUTH_SIG), "{sender}: {refused}");
    }
    assert_eq!(account_rows(&chain), vec![]);
    // auth-sig, for an account with no row: written, version 1.
    Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(alice, init(first(1, alice)))
        .get()?;
    assert_eq!(
        account_row(&chain, alice),
        Some(Account {
            account: alice,
            version: 1,
            suite: 2,
            first_contact: first(1, alice),
            statement: None,
        })
    );
    // A SECOND TIME, with this key or another: refused, and the row is as it was. (Here an abort is right: it
    // is the creation that goes down, never a person's own transaction.)
    for p in [1, 2] {
        assert!(why(Wrapper::push_from(&chain, AUTH_SIG)
            .initAccount(alice, init(first(p, alice)))
            .get())
        .contains(HAS_KEYS));
    }
    assert_eq!(
        account_row(&chain, alice).unwrap().first_contact,
        first(1, alice)
    );
    // Over a row the account published itself: refused too.
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(3, bob))
        .get()?;
    assert!(why(Wrapper::push_from(&chain, AUTH_SIG)
        .initAccount(bob, init(first(4, bob)))
        .get())
    .contains(HAS_KEYS));
    assert_eq!(
        account_row(&chain, bob).unwrap().first_contact,
        first(3, bob)
    );
    // What is not a first-contact key is refused whoever sends it.
    let good = first(1, carol);
    for (record, reason) in [
        (
            InitKeys {
                suite: 1,
                first_contact: good.clone(),
                statement: None,
            },
            UNKNOWN_SUITE,
        ),
        (init(good[..64].to_vec()), NOT_FIRST_CONTACT),
        (init([good.clone(), vec![0]].concat()), NOT_FIRST_CONTACT),
        (init(vec![0; 65]), NOT_FIRST_CONTACT),
        (init(vec![]), NOT_FIRST_CONTACT),
    ] {
        assert!(why(Wrapper::push_from(&chain, AUTH_SIG)
            .initAccount(carol, record)
            .get())
        .contains(reason));
    }
    assert_eq!(account_row(&chain, carol), None);
    // After its first keys, the account's own publication does nothing, as over any row.
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(9, alice))
        .get()?;
    assert_eq!(
        account_row(&chain, alice).unwrap().first_contact,
        first(1, alice)
    );
    Ok(())
}

// ----------------------------------------------------------- publishAppKey

#[psibase::test_case(packages("KeyRoots"))]
fn an_app_has_one_row_an_account_whatever_is_sent_and_a_publication_over_it_does_nothing_and_does_not_abort(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    let publish = |account: AccountNumber, app: AccountNumber, kind: u8, key: Vec<u8>| {
        Wrapper::push_from(&chain, account)
            .publishAppKey(app, kind, key)
            .get()
    };
    publish(alice, NOTES, KIND_PLAIN, plain(1, alice, NOTES))?;
    let row = AppKey {
        account: alice,
        app: NOTES,
        kind: 1,
        key: plain(1, alice, NOTES),
    };
    assert_eq!(key_rows(&chain), vec![row.clone()]);
    // The same key again; another passkey's key; THE OTHER KIND: each succeeds and the row is the first one's.
    publish(alice, NOTES, KIND_PLAIN, plain(1, alice, NOTES))?;
    publish(alice, NOTES, KIND_PLAIN, plain(2, alice, NOTES))?;
    publish(alice, NOTES, KIND_EXTENDED, extended(1, alice, NOTES))?;
    assert_eq!(key_rows(&chain), vec![row.clone()]);
    // ANOTHER APP is another row, and one app's row never stands in another's way. An app may choose the extended kind.
    publish(alice, CHAT, KIND_EXTENDED, extended(1, alice, CHAT))?;
    assert_eq!(
        key_row(&chain, alice, CHAT),
        Some(AppKey {
            account: alice,
            app: CHAT,
            kind: 2,
            key: extended(1, alice, CHAT)
        })
    );
    // The row is the sender's own: what bob sends for an app is bob's.
    publish(bob, NOTES, KIND_PLAIN, plain(1, alice, NOTES))?;
    assert_eq!(key_row(&chain, alice, NOTES), Some(row));
    assert_eq!(
        key_rows(&chain)
            .iter()
            .map(|row| (row.account, row.app))
            .collect::<Vec<_>>(),
        vec![(alice, NOTES), (alice, CHAT), (bob, NOTES)]
    );
    // No row of first contact is needed for it, and none was made.
    assert_eq!(account_rows(&chain), vec![]);
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn a_key_is_of_its_kind_and_a_point_of_the_curve(chain: psibase::Chain) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    let publish = |app: AccountNumber, kind: u8, key: Vec<u8>| {
        why(Wrapper::push_from(&chain, alice)
            .publishAppKey(app, kind, key)
            .get())
    };
    let (short, long) = (plain(1, alice, NOTES), extended(1, alice, NOTES));
    for kind in [0, 3, 4, 255] {
        assert!(
            publish(NOTES, kind, short.clone()).contains(NOT_A_KIND),
            "kind {kind}"
        );
    }
    let mut off_curve = vec![0u8; 33];
    off_curve[0] = 2;
    off_curve[32] = 5;
    for (kind, bad) in [
        // A key of the other kind's size.
        (KIND_PLAIN, long.clone()),
        (KIND_EXTENDED, short.clone()),
        (KIND_PLAIN, short[..32].to_vec()),
        (KIND_PLAIN, vec![]),
        (KIND_PLAIN, vec![0; 33]),
        (KIND_PLAIN, off_curve.clone()),
        (KIND_EXTENDED, [off_curve, vec![1; 32]].concat()),
        (KIND_EXTENDED, long[..64].to_vec()),
    ] {
        assert!(
            publish(NOTES, kind, bad.clone()).contains(NOT_A_KEY),
            "{kind}: {}",
            hex(&bad)
        );
    }
    let unregistered = account!("abcdefghijklmnopqrstuvwx");
    assert!(unregistered.is_hashed());
    assert!(publish(unregistered, KIND_PLAIN, short.clone()).contains(NOT_AN_APP));
    assert!(publish(AccountNumber::new(0), KIND_PLAIN, short).contains(NOT_AN_APP));
    assert_eq!(key_rows(&chain), vec![]);
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn an_account_removes_its_own_row_for_an_app_and_may_publish_again(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(CHAT, KIND_PLAIN, plain(1, alice, CHAT))
        .get()?;
    Wrapper::push_from(&chain, bob)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, bob, NOTES))
        .get()?;
    // Bob removing "notes-x" removes BOB's row; alice's is hers alone to remove.
    Wrapper::push_from(&chain, bob).removeAppKey(NOTES).get()?;
    assert_eq!(
        key_rows(&chain)
            .iter()
            .map(|row| (row.account, row.app))
            .collect::<Vec<_>>(),
        vec![(alice, NOTES), (alice, CHAT)]
    );
    // No row: nothing is done, and it does not abort.
    Wrapper::push_from(&chain, bob).removeAppKey(NOTES).get()?;
    Wrapper::push_from(&chain, bob).removeAppKey(CHAT).get()?;
    Wrapper::push_from(&chain, alice)
        .removeAppKey(NOTES)
        .get()?;
    assert_eq!(
        key_rows(&chain)
            .iter()
            .map(|row| row.app)
            .collect::<Vec<_>>(),
        vec![CHAT]
    );
    // After a removal the app's row can be published again: of the other kind, or by another passkey's device.
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_EXTENDED, extended(2, alice, NOTES))
        .get()?;
    assert_eq!(
        key_row(&chain, alice, NOTES),
        Some(AppKey {
            account: alice,
            app: NOTES,
            kind: 2,
            key: extended(2, alice, NOTES)
        })
    );
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn an_account_removes_its_own_account_row_and_nobody_elses_and_may_publish_again(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, bob))
        .get()?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    // Bob's removal removes BOB's row: there is no argument that could name another's.
    Wrapper::push_from(&chain, bob).removeAccount().get()?;
    assert_eq!(account_row(&chain, bob), None);
    assert_eq!(
        account_row(&chain, alice).unwrap().first_contact,
        first(1, alice)
    );
    // No row: nothing is done, and it does not abort.
    Wrapper::push_from(&chain, bob).removeAccount().get()?;
    // An app's row is not the account's row: it stays.
    Wrapper::push_from(&chain, alice).removeAccount().get()?;
    assert_eq!(account_row(&chain, alice), None);
    assert!(key_row(&chain, alice, NOTES).is_some());
    // THE CURE for a row with a key the passkey does not make: after the removal the true key is published.
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(2, alice))
        .get()?;
    assert_eq!(
        account_row(&chain, alice).unwrap().first_contact,
        first(2, alice)
    );
    // The arguments are none: this one byte (the host packs the same, `NO_ARGUMENTS` in its transaction.ts).
    assert_eq!(hex(&psio::to_pssz(&())), "00");
    Ok(())
}

// -------------------------------------------------------------- the queries

const KEYS: &str = "account state kind key firstContact";

#[psibase::test_case(packages("KeyRoots"))]
fn what_to_seal_to_is_the_apps_key_or_first_contact_or_nothing_and_each_is_said(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    // alice: first contact and a key for notes-x. bob: first contact only. carol: nothing.
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    Wrapper::push_from(&chain, bob)
        .publishAccount(APP_KEYS_SUITE, first(1, bob))
        .get()?;
    let query = |app: &str| {
        format!("query {{ keysOf(accounts: [\"alice\", \"bob\", \"carol\", \"nobodyhere\", \"alice\"], app: \"{app}\") {{ {KEYS} }} }}")
    };
    let said = answer(&chain, carol, &query("notes-x"));
    let said = said["keysOf"].as_array().unwrap();
    let entry = |i: usize| {
        (
            said[i]["account"].as_str().unwrap(),
            said[i]["state"].as_str().unwrap(),
            said[i]["kind"].as_u64().unwrap(),
            unhex(said[i]["key"].as_str().unwrap()),
            unhex(said[i]["firstContact"].as_str().unwrap()),
        )
    };
    // In the order asked, an entry a name, a name asked twice answered twice.
    assert_eq!(said.len(), 5);
    assert_eq!(
        entry(0),
        ("alice", "key", 1, plain(1, alice, NOTES), first(1, alice))
    );
    assert_eq!(entry(1), ("bob", "first-contact", 0, vec![], first(1, bob)));
    assert_eq!(entry(2), ("carol", "no-keys", 0, vec![], vec![]));
    assert_eq!(entry(3), ("nobodyhere", "no-account", 0, vec![], vec![]));
    assert_eq!(entry(4), entry(0));
    // ANOTHER APP: alice's key for notes-x is not a key for chat. First contact covers it.
    let chat = answer(&chain, carol, &query("chat"));
    assert_eq!(chat["keysOf"][0]["state"], "first-contact");
    assert_eq!(chat["keysOf"][0]["key"], "");
    // A key with no first-contact row is still the key.
    Wrapper::push_from(&chain, carol)
        .publishAppKey(CHAT, KIND_EXTENDED, extended(1, carol, CHAT))
        .get()?;
    let chat = answer(&chain, alice, &query("chat"));
    assert_eq!(
        (
            chat["keysOf"][2]["state"].as_str(),
            chat["keysOf"][2]["kind"].as_u64(),
            chat["keysOf"][2]["firstContact"].as_str()
        ),
        (Some("key"), Some(2), Some(""))
    );
    assert_eq!(
        unhex(chat["keysOf"][2]["key"].as_str().unwrap()),
        extended(1, carol, CHAT)
    );
    // An account's first-contact key by itself.
    let one = |name: &str| {
        answer(&chain, carol, &format!("query {{ account(account: \"{name}\") {{ account state version suite firstContact }} }}"))["account"].clone()
    };
    assert_eq!(
        (
            one("alice")["state"].as_str(),
            one("alice")["version"].as_u64(),
            one("alice")["suite"].as_u64()
        ),
        (Some("first-contact"), Some(1), Some(2))
    );
    assert_eq!(
        unhex(one("alice")["firstContact"].as_str().unwrap()),
        first(1, alice)
    );
    assert_eq!(
        (
            one("carol")["state"].as_str(),
            one("carol")["version"].as_u64(),
            one("carol")["firstContact"].as_str()
        ),
        (Some("no-keys"), Some(0), Some(""))
    );
    assert_eq!(one("nobodyhere")["state"], "no-account");
    // At most 64 accounts a query.
    let many = |count: usize| {
        format!(
            "query {{ keysOf(accounts: [{}], app: \"chat\") {{ state }} }}",
            vec!["\"alice\""; count].join(", ")
        )
    };
    assert_eq!(
        answer(&chain, alice, &many(64))["keysOf"]
            .as_array()
            .unwrap()
            .len(),
        64
    );
    assert!(refusal(&ask_through(&chain, Some(alice), false, &many(65)))
        .contains("at most 64 accounts"));
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn any_signed_in_account_reads_the_keys_and_nobody_else(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    Wrapper::push_from(&chain, alice)
        .publishAccount(APP_KEYS_SUITE, first(1, alice))
        .get()?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    let keys = format!("query {{ keysOf(accounts: [\"alice\"], app: \"notes-x\") {{ {KEYS} }} }}");
    let one = "query { account(account: \"alice\") { state firstContact } }".to_string();
    for reader in [alice, bob, carol] {
        assert_eq!(answer(&chain, reader, &keys)["keysOf"][0]["state"], "key");
        assert_eq!(
            answer(&chain, reader, &one)["account"]["state"],
            "first-contact"
        );
    }
    // Nobody signed in: refused, with no data, whatever is asked.
    for query in [&keys, &one] {
        for reply in [
            ask_through(&chain, None, false, query),
            ask_through(&chain, None, true, query),
        ] {
            assert!(
                refusal(&reply).starts_with("permission denied: "),
                "{query}: {reply}"
            );
            let data = &reply["data"];
            assert!(
                data.is_null()
                    || data
                        .as_object()
                        .unwrap()
                        .values()
                        .all(|field| field.is_null()),
                "{reply}"
            );
        }
    }
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn an_account_is_told_its_own_published_keys_and_nobody_elses(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, alice, NOTES))
        .get()?;
    Wrapper::push_from(&chain, alice)
        .publishAppKey(CHAT, KIND_EXTENDED, extended(1, alice, CHAT))
        .get()?;
    Wrapper::push_from(&chain, bob)
        .publishAppKey(NOTES, KIND_PLAIN, plain(1, bob, NOTES))
        .get()?;
    let query = "query { myAppKeys { app kind key } }";
    let mine = |who: AccountNumber| {
        answer(&chain, who, query)["myAppKeys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["app"].as_str().unwrap().to_string(),
                    row["kind"].as_u64().unwrap(),
                    unhex(row["key"].as_str().unwrap()),
                )
            })
            .collect::<Vec<_>>()
    };
    // The query has no argument: it is about whoever asks.
    assert_eq!(
        mine(alice),
        vec![
            ("notes-x".to_string(), 1, plain(1, alice, NOTES)),
            ("chat".to_string(), 2, extended(1, alice, CHAT))
        ]
    );
    assert_eq!(
        mine(bob),
        vec![("notes-x".to_string(), 1, plain(1, bob, NOTES))]
    );
    assert_eq!(mine(carol), vec![]);
    Wrapper::push_from(&chain, alice).removeAppKey(CHAT).get()?;
    assert_eq!(mine(alice).len(), 1);
    assert!(refusal(&ask_through(&chain, None, false, query)).starts_with("permission denied: "));
    Ok(())
}
