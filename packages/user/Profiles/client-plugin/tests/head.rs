//! A PICTURE'S NEW ADDRESS WAITS FOR THE HEAD.
//!
//! The node sends a transaction's events when the transaction is applied,
//! before its block is the chain's head, and the service's host answers a
//! picture's bytes from the head. A view that was told of a picture
//! changed in block N while the head was N-1 asked the picture's address
//! at once, was answered the picture from before (or none) and kept it:
//! two devices of one person, one changing the picture, the other showing
//! the old one until its page was loaded again.
//!
//! So an update that says a held account's picture changed is put into
//! what is held, all of it, only when the host says the head is its block
//! or a later one (`host::subscribe_head`). Nothing is read for it and no
//! pause is asked. (The plugin's own cure until a read can name its block
//! in the address, gofractally/psibase#3129.)
//!
//! No node and no broker: the host of `common` is played. It sends a
//! block's events before the block is the head (`hold_head`) and says the
//! head when the test does (`head`). Each test names the fault it is there
//! to catch.

mod common;

use common::{changed, Host, Prepared, VIEW};
use psibase_client_plugin::kind;
use psibase_client_plugin::live::Live;
use serde_json::{json, Value};

const ME: &str = "{ me { displayName bio picture pictureBlock provider } }";

/// A page of alice's own profile, open and followed; the node sends a
/// block's events before the block is the head.
fn open(host: &mut Host) -> (Prepared, u64) {
    host.node_has("alice", "Alice", "");
    host.hold_head = true;
    let me = Prepared::new(ME);
    let page = host.open("profiles", VIEW, me.request("{}"));
    let item = host.item(page);
    assert!(item.followed);
    assert_eq!(
        me.read(&item.answer)["data"]["me"],
        json!({"displayName": "Alice", "bio": "", "picture": "", "pictureBlock": 0, "provider": ""})
    );
    (me, page)
}

/// What an answer says of the user: (name, picture, the picture's block).
fn said(me: &Prepared, item: &Live) -> (Value, Value, Value) {
    let user = &me.read(&item.answer)["data"]["me"];
    (
        user["displayName"].clone(),
        user["picture"].clone(),
        user["pictureBlock"].clone(),
    )
}

/// CATCHES: no hold at all (the page asks the address while the head is
/// the block before); a hold that any word of the head ends (the host
/// says the head it knows at once: the block before); a hold that also
/// keeps back what needs no bytes (words alone are in the event itself).
#[test]
fn a_picture_changed_in_a_block_that_is_not_the_head_is_said_when_the_head_is_there_and_once() {
    let mut host = Host::start();
    let (me, page) = open(&mut host);
    // Words alone, in block 44, while the head is 43: said at once.
    host.head = 43;
    host.block(
        44,
        vec![changed("alice", Some(("Alice B.", "")), None, None)],
    );
    assert_eq!(said(&me, &host.item(page)).0, "Alice B.");
    assert!(
        host.heads.is_empty(),
        "the head is not asked about for words"
    );
    // Alice's other device adds a picture: the event of block 45 comes while the head is 44.
    host.head = 44;
    host.block(45, vec![changed("alice", None, Some(true), None)]);
    assert!(
        host.items(page).is_empty(),
        "the page is told of the picture before the head has its block"
    );
    assert_eq!(host.open_heads().len(), 1);
    // The head is there: said once, with the block that makes it another address.
    host.head(45);
    let items = host.items(page);
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(
        said(&me, &items[0]),
        (json!("Alice B."), json!("/avatar/alice"), json!(45))
    );
    assert_eq!((items[0].block, items[0].followed), (45, true));
    // The head is let go of; nothing was read for it and no pause was asked.
    assert!(host.open_heads().is_empty(), "the head is still followed");
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    // The head moving on says nothing more.
    host.head(46);
    assert!(host.items(page).is_empty());
    assert_eq!(host.heads.len(), 1);
}

/// CATCHES: a hold of the picture alone (the name runs ahead of the
/// address, or "has a picture" shows with the address of before); a
/// taking down that is not held (the page draws the letter while the
/// host still answers the picture, and the next add finds the old bytes).
#[test]
fn everything_an_update_says_with_a_picture_waits_with_it_and_a_taking_down_waits_too() {
    let mut host = Host::start();
    let (me, page) = open(&mut host);
    host.head = 44;
    // New words and a picture in one event of block 45; more words of the same block after it.
    host.block(
        45,
        vec![changed("alice", Some(("Alice B.", "")), Some(true), None)],
    );
    host.block(
        45,
        vec![changed("alice", Some(("Alice C.", "")), None, None)],
    );
    assert!(
        host.items(page).is_empty(),
        "something of block 45 is said before the head has it"
    );
    host.head(45);
    let items = host.items(page);
    assert!(!items.is_empty());
    for item in &items {
        let (name, picture, block) = said(&me, item);
        assert!(
            name != "Alice" && picture == "/avatar/alice" && block == 45,
            "an answer that is of neither side of the change: {name} {picture} {block}"
        );
    }
    assert_eq!(said(&me, items.last().unwrap()).0, "Alice C.");
    // The picture is taken down in block 46, while the head is 45.
    host.block(46, vec![changed("alice", None, Some(false), None)]);
    assert!(
        host.items(page).is_empty(),
        "the page is told the picture is gone before the head has that block"
    );
    host.head(46);
    assert_eq!(
        said(&me, &host.item(page)),
        (json!("Alice C."), json!(""), json!(46))
    );
    assert!(host.open_heads().is_empty());
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
}

/// TWO CHANGES IN TWO BLOCKS ARE BOTH SAID, IN ORDER, each when its block
/// is the head. CATCHES: the second said with the first (its block is not
/// the head yet); one of the two lost.
#[test]
fn two_pictures_in_two_blocks_are_each_said_when_its_own_block_is_the_head() {
    let mut host = Host::start();
    let (me, page) = open(&mut host);
    host.head = 44;
    host.block(45, vec![changed("alice", None, Some(true), None)]);
    host.block(46, vec![changed("alice", None, Some(true), None)]);
    assert!(host.items(page).is_empty());
    host.head(45);
    let blocks = |host: &mut Host| -> Vec<Value> {
        host.items(page)
            .iter()
            .map(|item| said(&me, item).2)
            .collect()
    };
    assert_eq!(blocks(&mut host), vec![json!(45)]);
    host.head(46);
    assert_eq!(blocks(&mut host), vec![json!(46)]);
    assert!(host.open_heads().is_empty());
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
}

/// CATCHES: a hold that waits for the very block and no other (the host
/// says each new head it hears of, and may never say block N).
#[test]
fn a_head_that_jumps_past_the_block_ends_the_wait() {
    let mut host = Host::start();
    let (me, page) = open(&mut host);
    host.head = 44;
    host.block(45, vec![changed("alice", None, Some(true), None)]);
    host.block(46, vec![changed("alice", None, Some(false), None)]);
    assert!(host.items(page).is_empty());
    // The host never says 45 or 46: the head it says next is 47.
    host.head(47);
    let items = host.items(page);
    let last = items.last().expect("said once the head is past the block");
    assert_eq!(said(&me, last), (json!("Alice"), json!(""), json!(46)));
    assert!(items
        .iter()
        .all(|item| matches!(said(&me, item).2.as_u64(), Some(45 | 46))));
    assert!(host.open_heads().is_empty());
}

/// CATCHES: what was held is delivered, or kept waiting for, after the
/// query that asked is closed: the head and the service's events stay
/// followed for nobody.
#[test]
fn a_query_closed_before_the_head_is_there_is_told_nothing_and_nothing_stays_followed() {
    let mut host = Host::start();
    let (_, page) = open(&mut host);
    host.head = 44;
    host.block(45, vec![changed("alice", None, Some(true), None)]);
    assert_eq!(host.open_heads().len(), 1);
    // The page is closed (the person signed out, or left).
    host.withdraw(page);
    host.head(45);
    assert!(host.items(page).is_empty(), "told after it closed");
    assert!(host.open_heads().is_empty(), "the head is still followed");
    let service = *host.subscriptions.last().unwrap();
    assert!(
        host.cancelled.contains(&service),
        "the service's events are still followed, for nobody"
    );
    assert_eq!(host.subscriptions.len(), 1, "subscribed again, for nobody");
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    // A page opened afterwards is answered from the node, which has the picture.
    host.node.pictures.insert(common::kept("alice"));
    host.node.block = 46;
    let me = Prepared::new(ME);
    let again = host.open("profiles", VIEW, me.request("{}"));
    let item = host.items(again).pop().expect("answered");
    assert_eq!(said(&me, &item).1, "/avatar/alice");
}

/// THE PERSON SIGNS OUT while a picture waits: the host ends the
/// service's subscription and the page lets go of its query. CATCHES: the
/// wait going on for nobody; a subscription made again for nobody.
#[test]
fn signed_out_before_the_head_is_there_nothing_is_told_and_nothing_is_asked_again() {
    let mut host = Host::start();
    let (_, page) = open(&mut host);
    host.head = 44;
    host.block(45, vec![changed("alice", None, Some(true), None)]);
    host.end_subscription("not-signed-in");
    host.withdraw(page);
    assert!(host.items(page).is_empty());
    // (A guest is still told of blocks.)
    host.head(45);
    assert!(host.items(page).is_empty(), "told after signing out");
    assert!(host.open_heads().is_empty(), "the head is still followed");
    assert_eq!(host.subscriptions.len(), 1, "subscribed again, for nobody");
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
}

/// THE HEAD CANNOT BE FOLLOWED (the connection it came on is gone) while
/// a picture waits: nothing says its block is the head, so it is not
/// said. It is the subscription's own end: the answers say "not
/// followed", the plugin subscribes again at once, and what is held is
/// read once when following begins. CATCHES: the picture said although
/// no head ever had its block.
#[test]
fn a_head_that_is_lost_says_nothing_of_the_picture_and_following_begins_again() {
    let mut host = Host::start();
    let (me, page) = open(&mut host);
    host.head = 44;
    host.hold_subscriptions = true;
    host.block(45, vec![changed("alice", None, Some(true), None)]);
    host.end_heads(kind::LOST);
    let item = host.item(page);
    assert!(!item.followed);
    assert_eq!(said(&me, &item).1, "", "said with no head that has it");
    assert_eq!(host.subscriptions.len(), 2, "subscribed again at once");
    assert!(host.cancelled.contains(&host.subscriptions[0]));
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    // The node again: its answer is of block 46, where the picture is.
    host.node.pictures.insert(common::kept("alice"));
    host.node.block = 46;
    host.answer_subscription();
    host.block(47, vec![]);
    assert_eq!(host.reads.len(), 2);
    let item = host.item(page);
    assert!(item.followed);
    assert_eq!(said(&me, &item).1, "/avatar/alice");
}
