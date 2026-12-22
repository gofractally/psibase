//! The profiles service: what an account says of itself (a display name,
//! a few words, a preferred provider) and WHICH FILE IS ITS PICTURE.
//!
//! THE PICTURE IS NOT KEPT HERE. It is a file of the account's OWN files,
//! in the folder the Files app (`ipfs`) keeps there for this app:
//! `apps/profiles/picture` ([`PICTURE_FOLDER`], [`PICTURE_FILE`]). The
//! person stores it there (the Files app's client plugin writes it, in the
//! same transaction as `setAvatar`, within what the person lets this app
//! keep in their files: that is the limit of a picture's size, and none is
//! stated here). This service holds one row for it: the content id the
//! file had when the account said "this is my picture".
//!
//! WHAT KIND OF FILE IT IS IS CHECKED ONCE, WHEN THE ACCOUNT SAYS "THIS IS
//! MY PICTURE": the file is one stored chunk whose bytes a transaction can
//! read (that is how the Files app's client plugin writes an app's file),
//! and `setAvatar` reads how they begin and refuses what is none of the
//! four kinds of picture. The client plugin checks the same before
//! anything is stored, so only somebody who does not use it is refused
//! here. A content id names its bytes, so a row never names a file that is
//! no picture.
//!
//! THE FILE IS THE ACCOUNT'S AND CAN BE CHANGED BY ANY MEANS. So an account
//! HAS a picture only where the file at that place is still the one it
//! named ([`shown_picture`]: this service's row and the file store's
//! answer, both read by key). The query service answers `avatar(account)`
//! and serves `/avatar/<account>` by that one rule, and still serves the
//! bytes as a stranger's: only as one of the four kinds, by how they
//! begin, and sandboxed (`../../query-service`).
//!
//! (This app's PAGES are still kept in `sites`: `Cargo.toml` beside this
//! folder. Only the picture moved.)

/// The folder this app has in an account's own files (the Files app's
/// `apps/<app>`), where the account's picture is.
pub const PICTURE_FOLDER: &str = "apps/profiles";
pub use profiles_core::{picture_type, PICTURE_FILE};

/// THE FILE AT THE PICTURE'S PLACE of `account`'s own files, as the file
/// store has it now: its content id. A picture's file is ONE stored chunk,
/// kept as it is. `Err`: why what is there (or nothing) is none, in words
/// for the account. One read for the account's top folder and one for each
/// of the three names, all by key.
pub fn picture_file(
    account: psibase::AccountNumber,
) -> Result<psibase::PackageHandle, &'static str> {
    use psibase::ServiceWrapper;
    let found = r_ipfs::Wrapper::call()
        .resolve(
            account,
            PICTURE_FOLDER.to_string(),
            PICTURE_FILE.to_string(),
        )
        .filter(|found| found.kind == "file");
    let Some(file) = found else {
        return Err("there is no picture in your files: choose one on your profile");
    };
    // (A file of more than one chunk is sent by the node from its rows: no
    // service sees its bytes, so none could say what kind it is.)
    if !file.single_chunk {
        return Err("a picture is one file of at most 1,048,576 bytes");
    }
    if !file.encoding.is_empty() {
        return Err("a picture is stored as it is, not compressed");
    }
    psibase::package_handle_from_text(&file.handle)
        .ok_or("the file store named the picture by something that is no content id")
}

/// THE PICTURE `account` HAS: the content id it named (`setAvatar`), where
/// the file at the picture's place of its files is that very file now.
/// None: it has no picture (it named none, or took it down, or the file was
/// replaced or taken out since by whatever means).
///
/// THE ONE RULE for "has a picture": the query's answer and the address
/// both come from here, so one never says there is a picture where the
/// other has none. This service's row by its key, then [`picture_file`].
pub fn shown_picture(account: psibase::AccountNumber) -> Option<psibase::PackageHandle> {
    use psibase::Table;
    let row = tables::AvatarTable::with_service(SERVICE)
        .get_index_pk()
        .get(&account)?;
    (picture_file(account).ok()? == row.id).then_some(row.id)
}

/// HOW A PICTURE IS ANSWERED AT ITS ADDRESS, from the file store's own
/// reply for the file `id` names (`serveAppFile`: the bytes, or "not
/// changed"). The bytes are a stranger's, so:
///
/// - THE TYPE IS READ FROM HOW THE BYTES BEGIN, one of four
///   ([`picture_type`]); what `file` calls them, the file's name and the
///   request are not used. None of the four: nothing is answered (None).
/// - THE REPLY CAN NEVER RUN AS A PAGE: `X-Content-Type-Options: nosniff`
///   and `Content-Security-Policy: sandbox; default-src 'none'`, set here
///   whatever `file` carried.
/// - `ETag` is the file's content id and `Cache-Control: no-cache`: a
///   browser that has the picture asks only whether it changed.
pub fn picture_reply(
    id: &psibase::PackageHandle,
    file: psibase::HttpReply,
) -> Option<psibase::HttpReply> {
    use psibase::{HttpHeader, HttpReply};
    let headers = vec![
        HttpHeader::new("ETag", &format!("\"{}\"", psibase::package_handle_text(id))),
        HttpHeader::new("Cache-Control", "no-cache"),
        HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"),
        HttpHeader::new("X-Content-Type-Options", "nosniff"),
    ];
    match file.status {
        // (The browser has this very file: it was served as a picture.)
        304 => Some(HttpReply {
            status: 304,
            contentType: String::new(),
            body: Vec::new(),
            headers,
        }),
        200 => {
            let kind = picture_type(&file.body)?;
            Some(HttpReply {
                status: 200,
                contentType: kind.to_string(),
                body: file.body,
                headers,
            })
        }
        _ => None,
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

    /// THE ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which the
    /// account can be reached (`https://node.example`: the network's root
    /// origin as that node serves it). Public, as the profile is. A TABLE OF
    /// ITS OWN, so that the stored layout of `Profile` (deployed) is what it
    /// was: no row is migrated, and an account that has said none has no row.
    #[table(name = "ProviderTable", index = 1)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Provider {
        #[primary_key]
        pub account: AccountNumber,
        pub origin: String,
    }

    /// THE ACCOUNT'S PICTURE: WHICH FILE IT IS. The picture is a file of the
    /// account's own files (`apps/profiles/picture` in the Files app); this
    /// row holds the content id that file had when the account said "this
    /// is my picture" (`setAvatar`), and is erased when it takes the
    /// picture down (`removeAvatar`). Public, as the profile is. No row:
    /// the account has no picture. A table of its own, as the provider is.
    #[table(name = "AvatarTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Avatar {
        #[primary_key]
        pub account: AccountNumber,
        /// The 36 bytes of the file's content id (`psibase::PackageHandle`).
        /// The file at that path is the account's to change: a file that
        /// is no longer this one is not its picture until it says so again.
        pub id: psibase::PackageHandle,
    }
}

pub use profiles_core::{MAX_BIO, MAX_DISPLAY_NAME, MAX_PROVIDER};

/// Whether `origin` is the origin of a node as it is stored: `http://` or
/// `https://`, a host in lower case (letters, digits, `.`, `-`; or an IPv6
/// address in brackets), an optional port, and NOTHING after it (no path,
/// not even `/`; no query; no name or password). At most [`MAX_PROVIDER`] bytes.
pub fn valid_provider(origin: &str) -> bool {
    if origin.len() > MAX_PROVIDER {
        return false;
    }
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    let (host, port) = match rest.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((address, after))
                if !address.is_empty()
                    && address
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == b':') =>
            {
                (
                    None,
                    match after.strip_prefix(':') {
                        Some(port) => Some(port),
                        None if after.is_empty() => None,
                        None => return false,
                    },
                )
            }
            _ => return false,
        },
        None => match rest.split_once(':') {
            Some((host, port)) => (Some(host), Some(port)),
            None => (Some(rest), None),
        },
    };
    if let Some(host) = host {
        let label = |l: &str| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        };
        if host.is_empty() || !host.split('.').all(label) {
            return false;
        }
    }
    match port {
        Some(port) => {
            !port.is_empty()
                && port.len() <= 5
                && !port.starts_with('0')
                && port.bytes().all(|c| c.is_ascii_digit())
                && port.parse::<u32>().is_ok_and(|p| p <= 65535)
        }
        None => true,
    }
}

#[psibase::service(
    name = "profiles",
    tables = "tables",
    ui_events = "profiles_core::ui::ProfilesUi"
)]
pub mod service {
    use crate::tables::{Avatar, AvatarTable, Profile, ProfileTable, Provider, ProviderTable};
    use crate::PICTURE_FILE;
    use profiles_core::ui::ProfilesUi;
    use psibase::*;
    use psio::pssz::BoundedString;

    /// What `account` changed, said to everybody: a profile is public.
    /// The parts that are `Some` are their new values.
    fn changed(
        account: AccountNumber,
        words: Option<(String, String)>,
        picture: Option<bool>,
        provider: Option<String>,
    ) {
        // (Each text is within the bound its type declares: the action
        // refused a longer one before it wrote anything.)
        let (display_name, bio) = words.unzip();
        ProfilesUi::Changed {
            account,
            display_name: display_name.map(BoundedString),
            bio: bio.map(BoundedString),
            picture,
            provider: provider.map(BoundedString),
        }
        .emit_public();
    }

    /// The sender's display name (at most [`crate::MAX_DISPLAY_NAME`]
    /// characters) and words about themselves (at most
    /// [`crate::MAX_BIO`]).
    #[action]
    #[allow(non_snake_case)]
    fn setProfile(display_name: String, bio: String) {
        if let Some(why) = profiles_core::words_refused(&display_name, &bio) {
            abort_message(why);
        }
        let table = ProfileTable::new();

        let caller = get_sender();
        let new_profile = Profile {
            account: caller,
            display_name: display_name.clone(),
            bio: bio.clone(),
        };

        table.put(&new_profile).unwrap();
        changed(caller, Some((display_name, bio)), None, None);
    }

    #[action]
    #[allow(non_snake_case)]
    fn getProfile(account: AccountNumber) -> Option<Profile> {
        ProfileTable::read().get_index_pk().get(&account)
    }

    /// The sender's preferred provider: a node's origin (see
    /// [`crate::valid_provider`]). EMPTY: the sender names none any more
    /// (the row is removed). Nothing else of the profile is touched.
    #[action]
    #[allow(non_snake_case)]
    fn setProvider(origin: String) {
        let table = ProviderTable::new();
        let caller = get_sender();
        if origin.is_empty() {
            table.erase(&caller);
            changed(caller, None, None, Some(origin));
            return;
        }
        if !crate::valid_provider(&origin) {
            abort_message("not a node's origin");
        }
        table
            .put(&Provider {
                account: caller,
                origin: origin.clone(),
            })
            .unwrap();
        changed(caller, None, None, Some(origin));
    }

    /// The account's preferred provider; EMPTY: it has named none.
    #[action]
    #[allow(non_snake_case)]
    fn getProvider(account: AccountNumber) -> String {
        ProviderTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.origin)
            .unwrap_or_default()
    }

    /// THE SENDER'S PICTURE IS THE FILE `picture` OF THIS APP'S FOLDER IN THE
    /// SENDER'S OWN FILES (`apps/profiles/picture` in the Files app), as it
    /// is now. NO ARGUMENT: nobody names a file, an id or an account here.
    /// The service asks the file store what is at that path of the SENDER's
    /// files, in this transaction, and records its content id; so the
    /// picture is always a file its owner stored at that place, and the one
    /// transaction that stores the file (the Files app's client plugin
    /// writes it, before this action) is the one that makes it the picture.
    ///
    /// After: the account has that picture (`AvatarTable`; the query
    /// service's `avatar(account)` and `/avatar/<account>`). Said again
    /// after the file was replaced, the new file is the picture.
    ///
    /// Emits: `Changed` with `picture: true` (public) where the picture is
    /// another than before; the same file again says nothing.
    ///
    /// Refused: "there is no picture in your files: choose one on your
    /// profile" (nothing is at that path, or a folder is); "a picture is
    /// one file of at most 1,048,576 bytes"; "a picture is stored as it
    /// is, not compressed"; "a picture is stored where a transaction can
    /// read it, so that it can be checked" (its bytes are in the file
    /// store's other tier, which no action reads); "that file is not a
    /// picture: a picture is a PNG, JPEG, WebP or GIF image" (its bytes do
    /// not begin as one of the four does).
    #[action]
    #[allow(non_snake_case)]
    fn setAvatar() {
        let caller = get_sender();
        let id = match crate::picture_file(caller) {
            Ok(id) => id,
            Err(why) => abort_message(why),
        };
        let table = AvatarTable::new();
        // (The same file again: it was read when it was recorded, and an id
        // names its bytes.)
        if table
            .get_index_pk()
            .get(&caller)
            .is_some_and(|row| row.id == id)
        {
            return;
        }
        // WHAT KIND OF FILE IT IS, read here, once. Its bytes are in the
        // chain's state only in the file store's tier 0; the other tier is
        // read by no action.
        let readable = psibase::services::ipfs::Wrapper::call()
            .stat(vec![package_handle_text(&id)])
            .into_iter()
            .next()
            .flatten()
            .is_some_and(|file| file.tier == psibase::files_format::OBJECTIVE);
        if !readable {
            abort_message(
                "a picture is stored where a transaction can read it, so that it can be checked",
            );
        }
        // (The file as the file store answers it to this app, which is how
        // the picture's address gets it: what is checked is what is served.)
        let bytes = r_ipfs::Wrapper::call()
            .serveAppFile(
                SERVICE,
                caller,
                PICTURE_FILE.to_string(),
                HttpRequest {
                    host: String::new(),
                    method: "GET".to_string(),
                    target: "/".into(),
                    contentType: String::new(),
                    headers: Vec::new(),
                    body: Vec::new(),
                },
            )
            .filter(|file| file.status == 200)
            .map(|file| file.body)
            .unwrap_or_default();
        if crate::picture_type(&bytes).is_none() {
            abort_message(
                "that file is not a picture: a picture is a PNG, JPEG, WebP or GIF image",
            );
        }
        table
            .put(&Avatar {
                account: caller,
                id,
            })
            .unwrap();
        changed(caller, None, Some(true), None);
    }

    /// The sender has no picture any more: the row is erased. THE FILE IS
    /// NOT ASKED FOR AND NOT TOUCHED (it is the sender's, in their own
    /// files; the client plugin takes it out in the same transaction where
    /// the Files app allows that), so a picture can always be taken down:
    /// also where the file is already gone, and where the sender no longer
    /// lets this app store in their files.
    ///
    /// Emits: `Changed` with `picture: false` (public) where there was a
    /// picture; with none, nothing. Never refused.
    #[action]
    #[allow(non_snake_case)]
    fn removeAvatar() {
        let caller = get_sender();
        let table = AvatarTable::new();
        if table.get_index_pk().get(&caller).is_none() {
            return;
        }
        table.erase(&caller);
        changed(caller, None, Some(false), None);
    }
}

#[cfg(test)]
mod tests;
