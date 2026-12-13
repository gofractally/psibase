//! `profiles`: what an account says of itself. A display name and a few
//! words are a row here. THE PICTURE IS NOT KEPT HERE
//! (gofractally/psibase#2524): it is a file of the person's OWN files, at
//! one fixed path (`picture::path`: `/apps/profiles/avatar`), written by
//! the person's own account through the Files app's plugin, paid for by
//! them, and gone when they remove it. This service has no action and no
//! row for it; the query service (`profiles+1`) answers
//! `/avatar/<account>` by reading that file, and only where its bytes are
//! a picture (`picture::kind`).

/// An account's picture: where it is, and what is one.
pub mod picture {
    /// The app's folder in an account's files (the file store's
    /// `apps/<app>`), which only the account itself writes, under the grant
    /// it gave this app.
    pub const FOLDER: &str = "apps/profiles";
    /// The file's name in that folder. No ending: what it is, is read from
    /// its bytes and never from a name.
    pub const FILE: &str = "avatar";
    /// The most bytes of a picture (what it has always been: 100 KiB).
    pub const MAX_SIZE: usize = 100 * 1024;
    /// What the app asks the person to let it store: one picture, and the
    /// folder that names it.
    pub const QUOTA: u64 = 128 * 1024;

    /// The path of the picture in an account's files.
    pub fn path() -> String {
        format!("/{FOLDER}/{FILE}")
    }

    /// What these bytes are, by their first bytes: `image/png`,
    /// `image/jpeg` or `image/webp`; none for anything else (SVG, HTML and
    /// GIF among them). Nothing is decoded: a picture is only ever sent as
    /// a picture, never as a document, so what follows the first bytes
    /// cannot act.
    pub fn kind(bytes: &[u8]) -> Option<&'static str> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
            Some("image/png")
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Some("image/jpeg")
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some("image/webp")
        } else {
            None
        }
    }

    /// Why these bytes are not stored as a picture, in plain words; none:
    /// they are one.
    pub fn refusal(bytes: &[u8]) -> Option<&'static str> {
        if bytes.is_empty() {
            Some("That file is empty.")
        } else if kind(bytes).is_none() {
            Some("That file is not a picture. A picture is a PNG, JPEG or WebP image.")
        } else if bytes.len() > MAX_SIZE {
            Some("That picture is too large. A picture is at most 100 KiB.")
        } else {
            None
        }
    }

    #[test]
    fn a_picture_is_told_by_its_first_bytes() {
        assert_eq!(kind(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("image/png"));
        assert_eq!(kind(b"\xff\xd8\xff\xe0\0\x10JFIF"), Some("image/jpeg"));
        assert_eq!(kind(b"RIFF\x24\0\0\0WEBPVP8 "), Some("image/webp"));
        for not in [&b""[..], b"GIF89a", b"<svg xmlns=\"http://www.w3.org/2000/svg\">", b"<!doctype html>", b"RIFF\x24\0\0\0WAVE", b"\x89PNG", b"hello"] {
            assert_eq!(kind(not), None, "{not:?}");
        }
        assert_eq!(refusal(b"\x89PNG\r\n\x1a\n"), None);
        assert!(refusal(&[b"\x89PNG\r\n\x1a\n".to_vec(), vec![0; MAX_SIZE]].concat()).unwrap().contains("too large"));
        assert_eq!(path(), "/apps/profiles/avatar");
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;


    #[table(name = "ProfileTable", index = 0)]
    #[derive(
        Default,
        psio::GraphqlObject,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Profile {
        #[primary_key]
        pub account: AccountNumber,

        pub display_name: String,
        pub bio: String,
    }
}

#[psibase::service(name = "profiles", tables = "tables")]
pub mod service {
    use crate::tables::{Profile, ProfileTable};
    use psibase::*;

    #[action]
    #[allow(non_snake_case)]
    fn setProfile(display_name: String, bio: String) {
        let table = ProfileTable::new();

        let caller = get_sender();
        let new_profile = Profile {
            account: caller,
            display_name: display_name.clone(),
            bio: bio.clone(),
        };

        table.put(&new_profile).unwrap();
    }

    #[action]
    #[allow(non_snake_case)]
    fn getProfile(account: AccountNumber) -> Option<Profile> {
        ProfileTable::read().get_index_pk().get(&account)
    }
}

#[cfg(test)]
mod tests;
