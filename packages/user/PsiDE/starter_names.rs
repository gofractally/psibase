//! The terminal preview and the project writer use the same names as the
//! browser. The caller must first validate the ASCII Psibase account.
pub(super) fn names(account: &str) -> (String, String) {
    let mut title = String::new();
    for part in account.split('-') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            title.push(first.to_ascii_uppercase());
            title.push_str(chars.as_str());
        }
    }
    (account.replace('-', "_"), title)
}
