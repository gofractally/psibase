//! The user's own picture (`set_picture`, `remove_picture`): the bytes the
//! view hands over become ONE transaction of the service's
//! `uploadAvatar(image, contentType)`; what is not a picture, or is too
//! large, is refused before anything is sent; taking it away is one
//! transaction of `removeAvatar()`. No node and no broker: a host is played
//! here.

mod common;

use common::Host;
use profiles_client_plugin::api::Profile;
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::method;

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
fn a_picture_is_one_transaction_of_upload_avatar_with_its_bytes() {
    let mut host = Host::start();
    // (The service does not look inside; neither does the plugin.)
    let reply = host.set_picture(b"hello", "image/png");
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    let id: String = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(id, "cd".repeat(32));
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, method!("uploadAvatar"));
    // (PNG is 0 in the service's list of picture kinds.) The bytes are the
    // bytes handed over, every one: also those that are no text.
    assert_eq!(
        host.submitted[0][0].data,
        psio::to_pssz(&(b"hello".to_vec(), 0u8))
    );
    // A JPEG (1), with bytes of every value.
    let all: Vec<u8> = (0..=255).collect();
    let reply = host.set_picture(&all, "image/jpeg");
    assert_eq!(reply.method, OK);
    assert_eq!(host.submitted[1][0].data, psio::to_pssz(&(all, 1u8)));
}

#[test]
fn what_is_not_a_picture_or_is_too_large_is_refused_and_nothing_is_sent() {
    let mut host = Host::start();
    for (image, content_type) in [
        (&b"hello"[..], "text/html"),
        (b"hello", "image/svg+xml"),
        (b"", "image/png"),
    ] {
        let reply = host.set_picture(image, content_type);
        assert_eq!(reply.method, ERROR, "{image:?} as {content_type}");
    }
    // One byte more than the service takes (100 KiB); exactly that many is taken.
    let large = vec![7u8; 100 * 1024 + 1];
    assert_eq!(host.set_picture(&large, "image/png").method, ERROR);
    assert!(host.submitted.is_empty());
    assert_eq!(host.set_picture(&large[1..], "image/png").method, OK);
}

#[test]
fn the_picture_shows_on_the_profile_that_is_held() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.follow_me();
    assert_eq!(host.mine().avatar, "");
    let reads = host.reads.len();
    assert_eq!(host.set_picture(b"hello", "image/png").method, OK);
    // Held as of the block the transaction was applied in: the node is not asked again to learn of it.
    assert_eq!(host.mine().avatar, "/avatar/alice");
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn an_account_with_no_profile_yet_is_not_given_one_by_a_picture() {
    let mut host = Host::start();
    assert_eq!(host.set_picture(b"hello", "image/png").method, OK);
    let mine = host.mine();
    assert_eq!((mine.display_name.as_str(), mine.avatar.as_str()), ("", ""));
}

#[test]
fn taking_the_picture_away_is_one_transaction_of_remove_avatar_and_the_profile_held_has_none() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.node.pictures.insert("alice".to_string());
    host.follow_me();
    assert_eq!(host.mine().avatar, "/avatar/alice");
    let reads = host.reads.len();
    let id: String =
        psio::from_pssz(&host.view("remove_picture", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(id, "cd".repeat(32));
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, method!("removeAvatar"));
    assert_eq!(host.submitted[0][0].data, psio::to_pssz(&()));
    // Held as of the block it was applied in (the node here still says there is one: it is not asked).
    assert_eq!(host.mine().avatar, "");
    assert_eq!(host.reads.len(), reads);
    // Only Profiles' own view takes it away.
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
fn a_chosen_file_is_read_from_the_host_and_is_one_transaction_of_upload_avatar() {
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
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, method!("uploadAvatar"));
    assert_eq!(host.submitted[0][0].data, psio::to_pssz(&(file, 0u8)));
    // Held as the page's own picture is: the profile that is held has it.
    assert_eq!(host.mine().avatar, "/avatar/alice");
}

#[test]
fn the_kind_of_picture_is_read_from_how_the_file_begins_whatever_it_is_named() {
    // (The service's list of kinds: PNG 0, JPEG 1, GIF 2, WebP 3.)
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
        host.chosen = vec![("notes.txt".to_string(), file.clone())];
        assert_eq!(choose(&mut host), Ok(true), "{content_type}");
        let kind = psibase::image_content_type::parse(content_type).unwrap();
        assert_eq!(
            host.submitted[0][0].data,
            psio::to_pssz(&(file, kind)),
            "{content_type}"
        );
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
