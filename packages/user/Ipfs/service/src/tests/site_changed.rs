//! On a simulated chain: WHEN A CHANGE OF AN ACCOUNT'S SITE IS PROVEN AND
//! TOLD (gofractally/psibase#3435).
//!
//! What is served as an account's pages is the folder its code entry
//! names, where the store holds it as published (`published.rs`). The
//! store takes the entry up in `followEntry`, and THERE the change is
//! proven (the merkle event `SiteSet`) and told to everybody (the UI
//! event `UI_SITE_CHANGED`): once, with the folder now published, or the
//! folder of all zeros where nothing is published any more. The host in a
//! person's browser asks for the app's plugin again when it hears it.
//!
//! A change of an account's FILES publishes nothing, also under `/site`:
//! it is told to the account as a change of its files (`UI_FILES_CHANGED`)
//! and to nobody as a change of its site.

use super::deploy::{own_ui_events, site_events};
use super::*;
use event_wire::Audience;

/// The folder a site event names where nothing is published.
const NOTHING: [u8; 32] = [0u8; 32];
/// No site event.
const NONE: Vec<[u8; 32]> = Vec::new();

/// This service's UI events since they were last taken: each change of a
/// site that was told, as (account, folder), and how many changes of an
/// account's files were told. Each event is held to its form: a site's
/// goes to everybody and is the account and the folder, 40 bytes; an
/// account's files' goes to that account alone and is the account.
fn told(chain: &Chain) -> (Vec<(AccountNumber, [u8; 32])>, usize) {
    let (mut sites, mut files) = (Vec::new(), 0);
    for (index, audience, data) in own_ui_events(chain) {
        let account = u64::from_le_bytes(data[..8].try_into().unwrap());
        match index {
            crate::UI_SITE_CHANGED => {
                assert_eq!(audience, Audience::Public, "a site's change is told to all");
                assert_eq!(data.len(), 40, "the account, then the folder");
                sites.push((AccountNumber::new(account), data[8..].try_into().unwrap()));
            }
            crate::UI_FILES_CHANGED => {
                assert_eq!(audience, Audience::of(&[account]), "files: to it alone");
                assert_eq!(data.len(), 8, "the account");
                files += 1;
            }
            other => panic!("the file store has no UI event of index {other}"),
        }
    }
    (sites, files)
}

/// A folder of one page that says `word`: stored, and at no path.
fn pages(chain: &Chain, who: AccountNumber, word: &str) -> Cid {
    put_tree(
        chain,
        who,
        &[("index.html", format!("<p>{word}</p>").as_bytes())],
    )
}

fn follow(chain: &Chain, sender: AccountNumber, account: AccountNumber) {
    Wrapper::push_from(chain, sender)
        .followEntry(account)
        .get()
        .unwrap();
}

/// A PUBLISH BY ENTRY: the account's `setcode.setEntry`, and `followEntry`.
/// No path of the account's files is changed.
#[psibase::test_case(packages("Ipfs"))]
fn a_publish_by_entry_is_proven_and_told_once_with_its_folder(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let one = pages(&chain, alice, "one");
    chain.finish_block();
    told(&chain);

    // The entry alone: the store has taken nothing up, and nothing is said.
    set_entry(&chain, alice, Some(&one));
    chain.finish_block();
    assert_eq!(told(&chain), (vec![], 0), "the entry alone");
    assert_eq!(site_events(&chain, alice), NONE, "the entry alone");

    // The store follows, sent by a stranger: proven, and told, once.
    follow(&chain, bob, alice);
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(
        told(&chain),
        (vec![(alice, one.digest)], 0),
        "the store took up the entry: told once, with the folder now published"
    );
    assert_eq!(site_events(&chain, alice), vec![one.digest]);

    // The two in one transaction, as every tool that publishes sends them.
    let two = pages(&chain, alice, "two");
    publish_folder(&chain, alice, &two);
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(two));
    assert_eq!(told(&chain), (vec![(alice, two.digest)], 0));
    assert_eq!(site_events(&chain, alice), vec![one.digest, two.digest]);
    assert_eq!(
        site_events(&chain, bob),
        NONE,
        "an event is under its own account's key"
    );
    Ok(())
}

/// THROUGH THE STORE'S `deploy`. It sets the code and the path `/site` and
/// publishes nothing: a tool sends the entry and the follow after it.
#[psibase::test_case(packages("Ipfs"))]
fn a_deploy_is_told_when_its_folder_is_published_and_once(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let deploy = |folder: &str| Wrapper::pack_from(alice).deploy(folder.into(), vec![], true);
    let v1 = pages(&chain, alice, "release 1");
    a.setPath("/v1".into(), v1.to_string()).get()?;
    chain.finish_block();
    told(&chain);

    // ONE TRANSACTION, as a tool sends a release: the store's deploy, the
    // entry, the follow. The path and what is published both change.
    let mut release = vec![deploy("/v1")];
    release.extend(psibase::publish_actions(
        alice,
        &psibase::files_format::Cid::node(v1.digest),
    ));
    assert_eq!(in_one_transaction(&chain, release), None);
    chain.finish_block();
    assert_eq!(entry_at(&chain, alice, "/site").unwrap().cid, v1);
    let (sites, _) = told(&chain);
    assert_eq!(sites, vec![(alice, v1.digest)], "one release, told once");
    assert_eq!(site_events(&chain, alice), vec![v1.digest]);

    // THE DEPLOY ALONE: `/site` is the new folder, and what is served is
    // the folder of before. Nothing is told of a site.
    let v2 = pages(&chain, alice, "release 2");
    a.setPath("/v2".into(), v2.to_string()).get()?;
    chain.finish_block();
    told(&chain);
    assert_eq!(in_one_transaction(&chain, vec![deploy("/v2")]), None);
    chain.finish_block();
    assert_eq!(entry_at(&chain, alice, "/site").unwrap().cid, v2);
    assert_eq!(published(&chain, alice), Some(v1));
    assert_eq!(
        told(&chain),
        (vec![], 1),
        "the deploy alone changed her files, and published nothing"
    );
    assert_eq!(site_events(&chain, alice), vec![v1.digest]);

    // ... and published: told, once.
    publish_site(&chain, alice);
    chain.finish_block();
    assert_eq!(told(&chain), (vec![(alice, v2.digest)], 0));
    assert_eq!(site_events(&chain, alice), vec![v1.digest, v2.digest]);
    Ok(())
}

/// AN UPLOAD UNDER `/site`, with no publish: of an account that has
/// published, and of one that never has.
#[psibase::test_case(packages("Ipfs"))]
fn an_upload_under_site_is_told_as_a_change_of_files_and_not_of_a_site(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let one = pages(&chain, alice, "one");
    Wrapper::push_from(&chain, alice)
        .setPath("/site".into(), one.to_string())
        .get()?;
    publish_site(&chain, alice);
    chain.finish_block();
    told(&chain);

    // A file put into the folder at `/site`: her files are another
    // folder, and what is published is the folder it was.
    put(&chain, alice, "/site/about.html", b"<p>about</p>");
    chain.finish_block();
    assert_ne!(entry_at(&chain, alice, "/site").unwrap().cid, one);
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(
        told(&chain),
        (vec![], 1),
        "her files changed, which she alone is told; her site did not"
    );
    assert_eq!(site_events(&chain, alice), vec![one.digest]);

    // Bob has published nothing: a folder at `/site`, and a file into it.
    let home = pages(&chain, bob, "bob");
    Wrapper::push_from(&chain, bob)
        .setPath("/site".into(), home.to_string())
        .get()?;
    put(&chain, bob, "/site/more.html", b"<p>more</p>");
    chain.finish_block();
    assert_eq!(published(&chain, bob), None);
    assert_eq!(told(&chain), (vec![], 2), "two changes of his files");
    assert_eq!(site_events(&chain, bob), NONE);
    Ok(())
}

/// A ROLL-BACK: the entry names an earlier folder again, and the store
/// follows. Nothing is uploaded and no path is changed.
#[psibase::test_case(packages("Ipfs"))]
fn a_roll_back_is_proven_and_told_once_with_the_earlier_folder(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    // Each release is kept in her files under its own name.
    let (one, two) = (pages(&chain, alice, "one"), pages(&chain, alice, "two"));
    a.setPath("/v1".into(), one.to_string()).get()?;
    a.setPath("/v2".into(), two.to_string()).get()?;
    publish_folder(&chain, alice, &one);
    publish_folder(&chain, alice, &two);
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(two));
    told(&chain);

    publish_folder(&chain, alice, &one);
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(
        told(&chain),
        (vec![(alice, one.digest)], 0),
        "the roll-back: told once, with the earlier folder"
    );
    assert_eq!(
        site_events(&chain, alice),
        vec![one.digest, two.digest, one.digest],
        "the latest event under the account's key is what is published"
    );
    Ok(())
}

/// A TAKE-DOWN: the entry is removed, and the store follows.
#[psibase::test_case(packages("Ipfs"))]
fn a_take_down_is_proven_and_told_once_with_the_folder_of_zeros(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    for who in [alice, bob] {
        let home = pages(&chain, who, &who.to_string());
        Wrapper::push_from(&chain, who)
            .setPath("/site".into(), home.to_string())
            .get()?;
        publish_site(&chain, who);
    }
    chain.finish_block();
    told(&chain);
    let hers = published(&chain, alice).unwrap();

    // The entry removed, alone: the store has let go of nothing yet.
    set_entry(&chain, alice, None);
    chain.finish_block();
    assert_eq!(told(&chain), (vec![], 0), "the entry removed, alone");
    // ... and the store follows, sent by a stranger. Her files stay.
    follow(&chain, bob, alice);
    chain.finish_block();
    assert_eq!(published(&chain, alice), None);
    assert!(entry_at(&chain, alice, "/site").is_some());
    assert_eq!(
        told(&chain),
        (vec![(alice, NOTHING)], 0),
        "the take-down: told once, with the folder of zeros"
    );
    assert_eq!(site_events(&chain, alice), vec![hers.digest, NOTHING]);

    // THE WHOLE TAKE-DOWN AS A TOOL SENDS IT, in one transaction: the
    // entry removed, the folder out of the files, the follow. Once.
    let was = published(&chain, bob).unwrap();
    assert_eq!(
        in_one_transaction(&chain, psibase::remove_site_actions(bob)),
        None
    );
    chain.finish_block();
    assert_eq!(published(&chain, bob), None);
    assert!(entry_at(&chain, bob, "/site").is_none());
    assert_eq!(told(&chain), (vec![(bob, NOTHING)], 1));
    assert_eq!(site_events(&chain, bob), vec![was.digest, NOTHING]);
    Ok(())
}

/// `followEntry` WHERE THE STORE AGREES WITH THE ENTRY ALREADY: nothing is
/// written, and nothing is proven or told.
#[psibase::test_case(packages("Ipfs"))]
fn a_follow_that_finds_the_store_in_agreement_proves_and_tells_nothing(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    chain.finish_block();
    told(&chain);

    // No entry, and nothing held.
    follow(&chain, alice, alice);
    follow(&chain, bob, alice);
    chain.finish_block();
    assert_eq!(told(&chain), (vec![], 0), "no entry and nothing held");
    assert_eq!(site_events(&chain, alice), NONE);

    // Published, and followed again by her and by a stranger.
    let one = pages(&chain, alice, "one");
    publish_folder(&chain, alice, &one);
    chain.finish_block();
    told(&chain);
    let proven = site_events(&chain, alice);
    follow(&chain, alice, alice);
    follow(&chain, bob, alice);
    chain.finish_block();
    assert_eq!(published(&chain, alice), Some(one));
    assert_eq!(told(&chain), (vec![], 0), "followed again, in agreement");
    assert_eq!(site_events(&chain, alice), proven);
    Ok(())
}

/// WHAT A BOOT DOES. A node boots a chain with every package's site
/// stored AFTER every package's postinstall (`create_boot_transactions`),
/// and each site published as any tool publishes one: its path, the
/// account's entry and the store's follow, in one group. One of those
/// postinstalls is the `init` of the `events` service, which holds the
/// tree of the block's merkle events from then on. So the store's guard
/// (`store::site_changed`: no emit where `events` does not hold the tree
/// yet, because an emit there fails) lets every site of a boot through:
/// each is proven and told, once, as any other publish, and the boot goes
/// through.
///
/// (The chain a test is handed is not booted so: `store_listings::booted`.)
#[test]
fn a_boot_publishes_its_sites_after_init_and_each_is_proven_and_told_once() {
    // Producers is named because every boot sends the chain's first producers to it in its
    // first block (`create_boot_transactions`) and no other package of this boot brings it in.
    let chain = super::store_listings::booted_sets(&["Ipfs", "Packages", "Producers"]);
    let (sites, _) = told(&chain);

    // The file store's own pages, for one.
    let own = published(&chain, IPFS).expect("the boot published the file store's own pages");
    assert_eq!(site_entry(&chain, IPFS), Some(own));
    assert!(sites.contains(&(IPFS, own.digest)), "{sites:?}");

    // Every site the boot told of: what is published for that account,
    // proven once and told once.
    for (account, folder) in &sites {
        let held = published(&chain, *account).map(|id| id.digest);
        assert_eq!(held, Some(*folder), "{account}: told what is published");
        assert_eq!(site_events(&chain, *account), vec![*folder], "{account}");
        let times = sites.iter().filter(|(who, _)| who == account).count();
        assert_eq!(times, 1, "{account}: told once");
    }
}
