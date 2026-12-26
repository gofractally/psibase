//! `profile.json` of an app folder: the app's profile as the app store
//! lists it (`packages/user/AppStore/STORE.md`). Apart from `psibase.json`,
//! which says what the folder's code and site are.

/// The file's name in the app's folder.
pub const APP_PROFILE: &str = "profile.json";

/// The store's categories (`appstore::CATEGORIES`): an app is in one.
pub const CATEGORIES: &[&str] = &[
    "games",
    "productivity",
    "money",
    "social",
    "tools",
    "media",
    "developer",
    "network",
];
pub const MAX_NAME: usize = 40;
pub const MAX_LINE: usize = 100;
/// The most bytes of a person's files a listing may state that its app
/// needs (`minQuota`): the file store's largest grant
/// (`ipfs::apps::MAX_QUOTA`, 1 TiB). An app that states more could never
/// be added.
pub const MAX_MIN_QUOTA: u64 = 1 << 40;

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct AppLinks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// A member that is not known is passed over: the file may say more than
/// the store reads.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct AppProfile {
    /// The app's name, as people are shown it. At most 40 bytes.
    pub name: String,
    /// One line about it. At most 100 bytes.
    #[serde(default)]
    pub summary: String,
    /// One of `CATEGORIES`.
    pub category: String,
    #[serde(default)]
    pub links: AppLinks,
    /// The bytes of a person's files the app needs to work, where the
    /// 262,144 every added app is given are not enough. A person who adds
    /// the app is asked for the larger of the two. At most
    /// `MAX_MIN_QUOTA`. Absent: what every app is given is enough.
    #[serde(default, rename = "minQuota", skip_serializing_if = "Option::is_none")]
    pub min_quota: Option<u64>,
}

impl AppProfile {
    /// Reads and checks a `profile.json`: what the store would refuse is
    /// said here, in words, before anything is sent.
    pub fn parse(text: &str) -> Result<AppProfile, anyhow::Error> {
        // (Said in the store's words, before the member is read as a number: a fraction, a negative number or
        // text here is what the store shows as a listing it cannot read, and an app nobody can add.)
        let stated = serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|json| json.get("minQuota").cloned())
            .filter(|stated| !stated.is_null());
        if stated.is_some_and(|stated| !stated.as_u64().is_some_and(|bytes| bytes <= MAX_MIN_QUOTA))
        {
            return Err(anyhow::anyhow!(
                "{APP_PROFILE}: \"minQuota\" is a whole number of bytes, at most 1,099,511,627,776 (the most of a person's files any app may be given)"
            ));
        }
        let profile: AppProfile =
            serde_json::from_str(text).map_err(|e| anyhow::anyhow!("{APP_PROFILE}: {e}"))?;
        let plain = |text: &str| text == text.trim() && !text.chars().any(|c| c.is_control());
        if profile.name.is_empty() || profile.name.len() > MAX_NAME || !plain(&profile.name) {
            return Err(anyhow::anyhow!(
                "{APP_PROFILE}: \"name\" is 1 to {MAX_NAME} bytes of text on one line"
            ));
        }
        if profile.summary.len() > MAX_LINE || !plain(&profile.summary) {
            return Err(anyhow::anyhow!(
                "{APP_PROFILE}: \"summary\" is at most {MAX_LINE} bytes of text on one line"
            ));
        }
        if !CATEGORIES.contains(&profile.category.as_str()) {
            return Err(anyhow::anyhow!(
                "{APP_PROFILE}: \"category\" is one of: {}",
                CATEGORIES.join(", ")
            ));
        }
        if profile
            .links
            .source
            .as_ref()
            .is_some_and(|link| !link.starts_with("https://") || link.len() > 200)
        {
            return Err(anyhow::anyhow!(
                "{APP_PROFILE}: the link \"source\" is an https address of at most 200 characters"
            ));
        }
        Ok(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_is_read_and_what_the_store_would_refuse_is_said_in_words() {
        let profile = AppProfile::parse(r#"{"name":"To do","summary":"A list of things to do","category":"productivity","links":{"source":"https://example.org/x"},"later":{"a":1}}"#).unwrap();
        assert_eq!(
            (
                profile.name.as_str(),
                profile.category.as_str(),
                profile.links.source.as_deref()
            ),
            ("To do", "productivity", Some("https://example.org/x"))
        );
        let refused = |text: &str| AppProfile::parse(text).unwrap_err().to_string();
        assert!(refused(r#"{"name":"","category":"tools"}"#).contains("\"name\""));
        assert!(refused(&format!(
            r#"{{"name":"{}","category":"tools"}}"#,
            "x".repeat(41)
        ))
        .contains("\"name\""));
        assert!(refused(r#"{"name":"A","category":"cooking"}"#).contains("one of: games"));
        assert!(
            refused(r#"{"name":"A","category":"tools","summary":"two\nlines"}"#)
                .contains("\"summary\"")
        );
        assert!(refused(
            r#"{"name":"A","category":"tools","links":{"source":"http://example.org"}}"#
        )
        .contains("https"));
        assert!(refused(r#"{"name":"A"}"#).contains("category"));
    }

    /// gofractally/psibase#2624. The fault this catches: a listing made with a `minQuota` the store cannot read
    /// or the file store can never grant, which is then an app nobody can add.
    #[test]
    fn what_an_app_states_it_needs_of_a_persons_files_is_checked_when_its_listing_is_made() {
        let with =
            |stated: &str| format!(r#"{{"name":"A","category":"tools","minQuota":{stated}}}"#);
        let read = |stated: &str| {
            AppProfile::parse(&with(stated))
                .map(|profile| profile.min_quota)
                .map_err(|e| e.to_string())
        };
        // Absent, or null: what every app is given is enough.
        assert_eq!(
            AppProfile::parse(r#"{"name":"A","category":"tools"}"#)
                .unwrap()
                .min_quota,
            None
        );
        assert_eq!(read("null"), Ok(None));
        assert_eq!(read("0"), Ok(Some(0)));
        assert_eq!(read("3145728"), Ok(Some(3_145_728)));
        // The file store's largest grant is the most; one byte more is refused, in words.
        assert_eq!(read("1099511627776"), Ok(Some(MAX_MIN_QUOTA)));
        for bad in [
            "1099511627777",
            "18446744073709551615",
            "-1",
            "1.5",
            "\"3 MB\"",
            "\"262144\"",
            "true",
            "[1]",
        ] {
            let said = read(bad).unwrap_err();
            assert!(
                said.contains("\"minQuota\" is a whole number of bytes, at most 1,099,511,627,776"),
                "{bad}: {said}"
            );
        }
    }
}
