//! What the profiles service and its client plugin both say: the limits
//! of a profile, and the service's UI events. Declarations only: the
//! service emits a value, the plugin decodes the same value, and what
//! each does with it is its own code.

/// The most characters of a display name.
pub const MAX_DISPLAY_NAME: usize = 50;
/// The most characters of the words about oneself.
pub const MAX_BIO: usize = 300;
/// The most bytes of a provider's origin.
pub const MAX_PROVIDER: usize = 128;

/// The most bytes a character takes (UTF-8).
const MAX_CHAR_BYTES: usize = 4;
/// The most bytes of the data of one UI event.
pub const MAX_EVENT_DATA: usize = 2048;
/// The most bytes of the data of a [`ui::ProfilesUi::Changed`]: the
/// account, the three texts at their longest, and the record's own
/// bookkeeping (a generous 128 bytes for offsets, lengths and options).
pub const MAX_CHANGED_DATA: usize =
    8 + MAX_CHAR_BYTES * (MAX_DISPLAY_NAME + MAX_BIO) + MAX_PROVIDER + 128;
const _: () = assert!(MAX_CHANGED_DATA <= MAX_EVENT_DATA);

/// Why these words are not a profile's, in plain words; `None`: they are.
/// A character is a `char`, as the page counts them.
pub fn words_refused(display_name: &str, bio: &str) -> Option<&'static str> {
    // (Bytes first: a text of more bytes than the longest of that many
    // characters is not counted through.)
    if display_name.len() > MAX_CHAR_BYTES * MAX_DISPLAY_NAME
        || display_name.chars().count() > MAX_DISPLAY_NAME
    {
        return Some("a display name is at most 50 characters");
    }
    if bio.len() > MAX_CHAR_BYTES * MAX_BIO || bio.chars().count() > MAX_BIO {
        return Some("the words about yourself are at most 300 characters");
    }
    None
}

/// THE SERVICE'S UI EVENTS.
pub mod ui {
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ProfilesUi {
        /// `account` CHANGED ITS PROFILE. Each part that is there is that
        /// part's NEW VALUE, whole; a part that is not there was not
        /// touched by the action and is as a reader holds it. Sent to
        /// everybody: a profile is public. A reader that holds the
        /// account's row replaces those parts of it and asks nothing of
        /// the node; a reader that does not hold it drops the event.
        ///
        /// - `display_name`, `bio`: `setProfile` (both, always together).
        /// - `picture`: `true` after `uploadAvatar` (the account has a
        ///   picture, and it is another than before), `false` after
        ///   `removeAvatar`. The block of the change is the block the
        ///   event is delivered with.
        /// - `provider`: `setProvider` (empty: the account names none).
        #[bit(0)]
        Changed {
            account: AccountNumber,
            display_name: Option<String>,
            bio: Option<String>,
            picture: Option<bool>,
            provider: Option<String>,
        },
    }
}
