#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    /// The landing page's one query, as its client plugin puts it.
    fn installed(chain: &psibase::Chain, accounts: &[&str]) -> Value {
        let fields: String = accounts.iter().enumerate().map(|(i, account)| format!(r#" a{i}: installed(account: "{account}")"#)).collect();
        chain.graphql::<Value>(crate::Wrapper::SERVICE, &format!("query {{{fields} }}")).unwrap()
    }

    #[psibase::test_case(packages("Www"))]
    fn an_account_with_a_front_page_is_installed_and_no_other(chain: psibase::Chain) -> Result<(), psibase::Error> {
        // www itself has a front page; accounts is an account with no site;
        // contacts and ipfs are not on this chain at all.
        let answer = installed(&chain, &["www", "accounts", "contacts", "ipfs"]);
        assert_eq!(answer, json!({ "data": { "a0": true, "a1": false, "a2": false, "a3": false } }));
        Ok(())
    }

    #[psibase::test_case(packages("Www", "Contacts"))]
    fn an_app_installed_later_is_installed(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let answer = installed(&chain, &["contacts", "ipfs"]);
        assert_eq!(answer, json!({ "data": { "a0": true, "a1": false } }));
        Ok(())
    }
}
