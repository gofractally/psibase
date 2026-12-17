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
    assert_eq!(host.submitted[0][0].method, "uploadAvatar");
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
    assert_eq!(host.mine().avatar, "/avatar/alice");
    let reads = host.reads.len();
    let id: String =
        psio::from_pssz(&host.view("remove_picture", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(id, "cd".repeat(32));
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, "removeAvatar");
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
