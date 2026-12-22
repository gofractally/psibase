//! The user's own picture (`set_picture`, `choose_picture`,
//! `remove_picture`). The picture is a file of the user's OWN files, so
//! setting it is ONE transaction of two apps' actions: the Files app's
//! plugin writes the file into the transaction this plugin opened, and
//! this app's `setAvatar()` follows. What is not a picture (by how its
//! bytes begin), or is too large, is refused before anything is asked of
//! anybody; where the Files app does not write, nothing is sent. Taking
//! the picture down is one transaction that can always be made: the file
//! goes with it only where the Files app can take it out. No node and no
//! broker: a host, and the Files app's plugin, are played here.

mod common;

use common::Host;
use profiles_client_plugin::api::Profile;
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};

/// The services and methods of the one transaction that was submitted.
fn one_transaction(host: &Host) -> Vec<(&str, &str)> {
    assert_eq!(host.submitted.len(), 1, "one transaction");
    host.services[0]
        .iter()
        .map(String::as_str)
        .zip(
            host.submitted[0]
                .iter()
                .map(|action| action.method.as_str()),
        )
        .collect()
}

fn failure(reply: &Envelope) -> String {
    assert_eq!(reply.method, ERROR);
    psio::from_pssz::<String>(&reply.body).unwrap()
}

trait Pictures {
    fn set_picture(&mut self, image: &[u8], content_type: &str) -> Envelope;
    fn mine(&mut self) -> Profile;
}

impl Pictures for Host {
    fn set_picture(&mut self, image: &[u8], content_type: &str) -> Envelope {
        self.ask(
            "profiles",
            common::VIEW,
            "set_picture",
            psio::to_pssz(&(image.to_vec(), content_type.to_string())),
        )
    }

    fn mine(&mut self) -> Profile {
        psio::from_pssz::<Option<Profile>>(
            &self
                .view("profile", psio::to_pssz(&("alice".to_string(),)))
                .unwrap(),
        )
        .unwrap()
        .unwrap_or_default()
    }
}

#[test]
fn a_picture_is_one_transaction_the_file_into_the_users_files_then_set_avatar() {
    let mut host = Host::start();
    let picture = png(300);
    let reply = host.set_picture(&picture, "image/png");
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    let id: String = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(id, "cd".repeat(32));
    // ONE transaction: the Files app's write of the file first (its
    // actions, added by its plugin), then this app's own word that the
    // file is the picture. The service is handed no bytes and no id.
    assert_eq!(
        one_transaction(&host),
        vec![
            ("ipfs", "putChunks"),
            ("ipfs", "setAppPath"),
            ("profiles", "setAvatar")
        ]
    );
    assert_eq!(host.submitted[0][2].data, psio::to_pssz(&()));
    // The Files app was asked once, for the file `picture` of this app's
    // folder, with the bytes handed over, every one.
    assert_eq!(host.files.asked, vec!["app_write_into"]);
    assert_eq!(host.submitted[0][0].data, picture);
    assert_eq!(
        host.submitted[0][1].data,
        psio::to_pssz(&(
            "picture".to_string(),
            ipfs_client_api::apps::id_of(&picture).to_vec()
        ))
    );
    assert_eq!((host.open_transactions(), host.dropped), (0, 0));

    // Another picture takes the place of the one before: the same file.
    let jpeg = [
        &[0xff, 0xd8, 0xff, 0xe0][..],
        &(0..=255).collect::<Vec<u8>>(),
    ]
    .concat();
    assert_eq!(host.set_picture(&jpeg, "image/jpeg").method, OK);
    assert_eq!(host.submitted.len(), 2);
    assert_eq!(host.submitted[1][0].data, jpeg);
}

/// THAT A FILE IS A PICTURE IS CHECKED BY THE PLUGIN FIRST, by how the bytes
/// begin, whatever the caller says they are: what is none is refused here,
/// before anything is asked of anybody. (The service checks the stored file
/// by the same rule; that is for somebody who does not use this plugin.)
#[test]
fn what_is_not_a_picture_or_is_too_large_is_refused_and_nothing_is_asked_of_anybody() {
    let mut host = Host::start();
    let picture = png(64);
    for (image, content_type) in [
        // Said to be something that is no picture.
        (&picture[..], "text/html"),
        (&picture[..], "image/svg+xml"),
        // Said to be a picture, and is none: a page, a drawing, words, nothing.
        (b"<!DOCTYPE html><script>alert(1)</script>", "image/png"),
        (b"<svg xmlns='http://www.w3.org/2000/svg'/>", "image/png"),
        (b"hello", "image/jpeg"),
        (b"\x89PNG", "image/png"),
        (b"", "image/png"),
    ] {
        let reply = host.set_picture(image, content_type);
        assert_eq!(reply.method, ERROR, "{image:?} as {content_type}");
    }
    assert_eq!(
        failure(&host.set_picture(b"hello", "image/png")),
        "That file is not a picture: a picture is a PNG, JPEG, WebP or GIF image."
    );
    // One byte more than a picture may be (100 KiB); exactly that many is taken.
    let large = png(100 * 1024 + 1);
    assert_eq!(host.set_picture(&large, "image/png").method, ERROR);
    assert!(host.submitted.is_empty());
    assert!(host.files.asked.is_empty(), "{:?}", host.files.asked);
    assert_eq!((host.open_transactions(), host.dropped), (0, 0));
    assert_eq!(
        host.set_picture(&large[..100 * 1024], "image/png").method,
        OK
    );
}

/// The kind of picture is what the bytes are, also where the caller says
/// another of the four: what the page is shown while the chain has not
/// said is the picture as it is.
#[test]
fn the_kind_of_a_picture_is_what_its_bytes_are_whatever_the_caller_says() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = common::Prepared::new("{ me { picture unsavedPicture { contentType image } } }");
    let page = host.open("profiles", common::VIEW, me.request("{}"));
    host.item(page);
    host.hold_transactions = true;
    let gif = [&b"GIF89a"[..], &[7; 6]].concat();
    host.send(
        "profiles",
        common::VIEW,
        "set_picture",
        psio::to_pssz(&(gif.clone(), "image/jpeg".to_string())),
    );
    let item = host.item(page);
    assert!(item.pending);
    assert_eq!(
        me.read(&item.answer)["data"]["me"]["unsavedPicture"],
        serde_json::json!({"contentType": "image/gif", "image": gif})
    );
}

#[test]
fn the_picture_shows_on_the_profile_that_is_held() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.follow_me();
    assert_eq!(host.mine().avatar, "");
    let reads = host.reads.len();
    assert_eq!(host.set_picture(&png(64), "image/png").method, OK);
    // Held as of the block the transaction was applied in: the node is not asked again to learn of it.
    assert_eq!(host.mine().avatar, "/avatar/alice");
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn an_account_with_no_profile_yet_is_not_given_one_by_a_picture() {
    let mut host = Host::start();
    assert_eq!(host.set_picture(&png(64), "image/png").method, OK);
    let mine = host.mine();
    assert_eq!((mine.display_name.as_str(), mine.avatar.as_str()), ("", ""));
}

/// THE USER HAS SAID THAT PROFILES MAY KEEP NOTHING IN THEIR FILES, and
/// said no when the Files app asked: nothing is sent, nothing is left
/// open, nothing is held as changed, and the person is told what is in the
/// way and the way to change it, in the words of the Files page.
#[test]
fn where_the_user_does_not_let_profiles_keep_files_nothing_is_sent_and_the_way_to_allow_it_is_said()
{
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = common::Prepared::new("{ me { picture unsavedPicture { contentType } } }");
    let page = host.open("profiles", common::VIEW, me.request("{}"));
    host.item(page);
    host.files.ended = true;
    host.files.declined = true;
    let reply = host.set_picture(&png(64), "image/png");
    assert_eq!(
        failure(&reply),
        "Profiles is not allowed to keep a picture in your files. Open Files, find profiles under Apps and press Allow again, then choose your picture once more."
    );
    assert!(host.submitted.is_empty());
    assert_eq!((host.open_transactions(), host.dropped), (0, 1));
    // The page was shown no picture on its way, and is shown none.
    assert!(host.items(page).is_empty());
    assert_eq!(host.mine().avatar, "");
}

/// THE FILES APP IS ASKING THE USER NOW (they ended Profiles' place and
/// have not said no): its own answer reaches the page as it is, word for
/// word, because the host reads in it where the question is and leads
/// there. Nothing is sent.
#[test]
fn while_the_files_app_asks_the_user_its_own_words_are_the_answer_and_nothing_is_sent() {
    let mut host = Host::start();
    host.files.ended = true;
    let reply = host.set_picture(&png(64), "image/png");
    assert_eq!(
        failure(&reply),
        "needs-user: ipfs grant-profiles: whether profiles may keep files for you is yours to decide, in Files"
    );
    assert!(host.submitted.is_empty());
    assert_eq!((host.open_transactions(), host.dropped), (0, 1));
    // The user said yes there: the same request, delivered again, goes through.
    host.files.ended = false;
    assert_eq!(host.set_picture(&png(64), "image/png").method, OK);
    assert_eq!(host.submitted.len(), 1);
}

/// A transaction the chain refuses: the picture that was shown on its way
/// is taken back out of what the page is shown, and the profile has none.
/// (The file was to be written by the same transaction: there is none.)
#[test]
fn a_picture_the_chain_refuses_is_taken_back_out_of_what_the_page_is_shown() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    let me = common::Prepared::new("{ me { picture unsavedPicture { contentType } } }");
    let page = host.open("profiles", common::VIEW, me.request("{}"));
    host.item(page);
    host.hold_transactions = true;
    let sent = host.send(
        "profiles",
        common::VIEW,
        "set_picture",
        psio::to_pssz(&(png(64), "image/png".to_string())),
    );
    let shown = host.item(page);
    assert!(shown.pending);
    assert_eq!(
        me.read(&shown.answer)["data"]["me"]["unsavedPicture"],
        serde_json::json!({"contentType": "image/png"})
    );
    host.refused("chain: there is no picture in your files: choose one on your profile");
    assert_eq!(host.reply(sent).expect("an answer").method, ERROR);
    let after = host.item(page);
    assert!(!after.pending);
    assert_eq!(
        me.read(&after.answer),
        serde_json::json!({"data": {"me": {"picture": "", "unsavedPicture": null}}})
    );
}

fn remove(host: &mut Host) -> Result<String, String> {
    host.view("remove_picture", psio::to_pssz(&()))
        .map(|body| psio::from_pssz::<String>(&body).unwrap())
}

/// A host on which alice has a profile and a picture, whose file is in her files.
fn with_a_picture() -> Host {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.node.pictures.insert("alice".to_string());
    host.files.picture = Some(png(64));
    host.follow_me();
    assert_eq!(host.mine().avatar, "/avatar/alice");
    host
}

#[test]
fn taking_the_picture_down_is_one_transaction_that_takes_the_file_out_too() {
    let mut host = with_a_picture();
    let reads = host.reads.len();
    assert_eq!(remove(&mut host), Ok("cd".repeat(32)));
    // ONE transaction: the Files app takes the file out, and this app's
    // own action takes the picture down.
    assert_eq!(
        one_transaction(&host),
        vec![("ipfs", "setAppPath"), ("profiles", "removeAvatar")]
    );
    assert_eq!(
        host.submitted[0][0].data,
        psio::to_pssz(&("picture".to_string(), Vec::<u8>::new()))
    );
    assert_eq!(host.submitted[0][1].data, psio::to_pssz(&()));
    // Held as of the block it was applied in (the node here still says there is one: it is not asked).
    assert_eq!(host.mine().avatar, "");
    assert_eq!(host.reads.len(), reads);
    // Only Profiles' own view takes it down.
    for (origin, from) in [
        ("shop", "shop"),
        ("shop", "shop/view"),
        ("shop", common::VIEW),
    ] {
        assert_eq!(
            host.ask(origin, from, "remove_picture", psio::to_pssz(&()))
                .method,
            ERROR,
            "{from} on {origin}"
        );
    }
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.open_transactions(), 0);
}

/// A PICTURE CAN ALWAYS BE TAKEN DOWN. Where the user no longer lets
/// Profiles change its folder in their files, the Files app would add
/// nothing; the picture is taken down all the same, in one transaction of
/// this app's own action alone (the file stays: it is the user's, to
/// delete in Files).
#[test]
fn the_picture_is_taken_down_also_where_the_user_ended_profiles_place_in_their_files() {
    let mut host = with_a_picture();
    host.files.ended = true;
    assert_eq!(remove(&mut host), Ok("cd".repeat(32)));
    assert_eq!(one_transaction(&host), vec![("profiles", "removeAvatar")]);
    assert_eq!(host.mine().avatar, "");
    assert_eq!(host.open_transactions(), 0);
}

/// ...and where the file is already gone (the user deleted it in Files):
/// the Files app is not asked to take out what is not there, which the
/// chain would refuse, and the whole transaction with it.
#[test]
fn the_picture_is_taken_down_also_where_its_file_is_already_gone() {
    let mut host = with_a_picture();
    host.files.picture = None;
    assert_eq!(remove(&mut host), Ok("cd".repeat(32)));
    assert_eq!(one_transaction(&host), vec![("profiles", "removeAvatar")]);
    assert_eq!(host.mine().avatar, "");
    assert_eq!(host.open_transactions(), 0);
}

// ---- `choose_picture`: the user chooses a file in the host's own chooser ----

fn png(len: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend((0..len.saturating_sub(8)).map(|i| (i % 251) as u8));
    bytes
}

fn choose(host: &mut Host) -> Result<bool, String> {
    host.view("choose_picture", psio::to_pssz(&()))
        .map(|body| psio::from_pssz::<bool>(&body).unwrap())
}

#[test]
fn a_chosen_file_is_read_from_the_host_and_is_the_same_one_transaction() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.follow_me();
    assert_eq!(host.mine().avatar, "");
    let file = png(5000);
    host.chosen = vec![("me.png".to_string(), file.clone())];
    assert_eq!(choose(&mut host), Ok(true));
    // The host's chooser, for one file, under the app's words.
    assert_eq!(host.choosers.len(), 1);
    let asked = &host.choosers[0];
    assert_eq!(
        (
            asked.title.as_str(),
            asked.multiple,
            asked.files,
            asked.folders
        ),
        ("Choose a picture", false, true, false)
    );
    // The file the user chose, by the number the host gave for it, whole.
    assert_eq!(host.file_reads, vec![(100, 0, 5000)]);
    // The same one transaction as a picture the page hands over.
    assert_eq!(
        one_transaction(&host),
        vec![
            ("ipfs", "putChunks"),
            ("ipfs", "setAppPath"),
            ("profiles", "setAvatar")
        ]
    );
    assert_eq!(host.submitted[0][0].data, file);
    // Held as the page's own picture is: the profile that is held has it.
    assert_eq!(host.mine().avatar, "/avatar/alice");
}

#[test]
fn the_kind_of_picture_is_read_from_how_the_file_begins_whatever_it_is_named() {
    let me = common::Prepared::new("{ me { unsavedPicture { contentType image } } }");
    let jpeg = [&[0xff, 0xd8, 0xff, 0xe0][..], &[7; 40]].concat();
    let gif = [&b"GIF89a"[..], &[7; 40]].concat();
    let webp = [&b"RIFF"[..], &[1, 2, 3, 4], b"WEBP", &[7; 40]].concat();
    for (file, content_type) in [
        (png(64), "image/png"),
        (jpeg, "image/jpeg"),
        (gif, "image/gif"),
        (webp, "image/webp"),
    ] {
        let mut host = Host::start();
        host.node_has("alice", "Alice", "");
        let page = host.open("profiles", common::VIEW, me.request("{}"));
        host.item(page);
        host.hold_transactions = true;
        host.chosen = vec![("notes.txt".to_string(), file.clone())];
        host.send(
            "profiles",
            common::VIEW,
            "choose_picture",
            psio::to_pssz(&()),
        );
        // What the page is shown until the chain has said: the file, as
        // the kind of picture its bytes are.
        assert_eq!(
            me.read(&host.item(page).answer)["data"]["me"]["unsavedPicture"],
            serde_json::json!({"contentType": content_type, "image": file}),
            "{content_type}"
        );
        assert_eq!(host.submitted[0][0].data, file, "{content_type}");
    }
}

#[test]
fn nothing_chosen_is_nothing_done() {
    let mut host = Host::start();
    assert_eq!(choose(&mut host), Ok(false));
    assert_eq!(host.choosers.len(), 1);
    assert!(host.file_reads.is_empty());
    assert!(host.submitted.is_empty());
}

#[test]
fn a_file_over_100_kib_is_not_read_at_all_and_exactly_100_kib_is_taken() {
    let mut host = Host::start();
    host.chosen = vec![("big.png".to_string(), png(100 * 1024 + 1))];
    assert_eq!(
        choose(&mut host),
        Err("That file is 101 KiB: a picture is at most 100 KiB.".to_string())
    );
    assert!(host.file_reads.is_empty());
    assert!(host.submitted.is_empty());
    host.chosen = vec![("fits.png".to_string(), png(100 * 1024))];
    assert_eq!(choose(&mut host), Ok(true));
    assert_eq!(host.submitted.len(), 1);
}

#[test]
fn a_file_that_is_no_picture_is_refused_in_plain_words_and_nothing_is_sent() {
    for file in [
        b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
        b"hello".to_vec(),
        b"RIFF\x01\x02\x03\x04WAVE and more".to_vec(),
        b"\x89PNG".to_vec(),
        Vec::new(),
    ] {
        let mut host = Host::start();
        // (Named as a picture: the name is not what decides.)
        host.chosen = vec![("me.png".to_string(), file.clone())];
        assert_eq!(
            choose(&mut host),
            Err(
                "That file is not a picture: a picture is a PNG, JPEG, WebP or GIF image."
                    .to_string()
            ),
            "{file:?}"
        );
        assert!(host.submitted.is_empty());
    }
}

#[test]
fn only_profiles_own_view_has_a_picture_chosen_and_nobody_else_is_shown_a_chooser() {
    let mut host = Host::start();
    host.chosen = vec![("me.png".to_string(), png(64))];
    for (origin, from) in [
        ("shop", "shop"),
        ("shop", "shop/view"),
        ("shop", common::VIEW),
        ("profiles", "shop"),
    ] {
        assert_eq!(
            host.ask(origin, from, "choose_picture", psio::to_pssz(&()))
                .method,
            ERROR,
            "{from} on {origin}"
        );
    }
    assert!(host.choosers.is_empty());
    assert!(host.file_reads.is_empty());
    assert!(host.submitted.is_empty());
}
