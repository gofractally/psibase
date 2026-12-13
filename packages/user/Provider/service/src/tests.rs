#[cfg(test)]
mod tests {
    use crate::{valid_address, valid_domain, Wrapper};
    use psibase::*;

    const ALICE: AccountNumber = account!("alice");
    const BOB: AccountNumber = account!("bob");

    #[test]
    fn host_names() {
        for d in ["psiber.net", "a.b-c.example", "x1.io"] {
            assert!(valid_domain(d), "{d}");
        }
        for d in [
            "",
            "localhost",
            "Psiber.net",
            "psiber.net.",
            "psiber.net:8080",
            "-a.net",
            "a-.net",
            "a..net",
            "a_b.net",
            "https://a.net",
            "a.net/x",
        ] {
            assert!(!valid_domain(d), "{d}");
        }
        assert!(!valid_domain(&format!("{}.net", "a".repeat(64))));
    }

    #[test]
    fn addresses() {
        for a in ["203.0.113.7", "2001:db8::1"] {
            assert!(valid_address(a), "{a}");
        }
        for a in [
            "",
            "203.0.113.7:8080",
            "[2001:db8::1]",
            "psiber.net",
            "1.2.3",
        ] {
            assert!(!valid_address(a), "{a}");
        }
    }

    fn graphql(chain: &Chain, query: &str) -> serde_json::Value {
        let reply: serde_json::Value = chain.graphql(Wrapper::SERVICE, query).unwrap();
        assert!(reply.get("errors").is_none(), "{reply}");
        reply["data"].clone()
    }

    #[psibase::test_case(packages("Provider"))]
    fn registry(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.new_account(ALICE)?;
        chain.new_account(BOB)?;

        // Nothing is registered for an account that is not a provider.
        let e = Wrapper::push_from(&chain, ALICE)
            .addDomain("psiber.net".into())
            .get()
            .unwrap_err();
        assert!(e.to_string().contains("not a registered provider"), "{e}");

        Wrapper::push_from(&chain, ALICE)
            .register(10, 20, 30, 1000)
            .get()?;
        Wrapper::push_from(&chain, ALICE)
            .addDomain("psiber.net".into())
            .get()?;
        Wrapper::push_from(&chain, ALICE)
            .addDomain("psiber.net".into())
            .get()?;
        Wrapper::push_from(&chain, ALICE)
            .setAddresses(vec!["203.0.113.7".into(), "2001:db8::1".into()])
            .get()?;

        for bad in ["Psiber.net", "psiber.net:8080", "localhost"] {
            assert!(
                Wrapper::push_from(&chain, ALICE)
                    .addDomain(bad.into())
                    .get()
                    .is_err(),
                "{bad}"
            );
        }
        assert!(Wrapper::push_from(&chain, ALICE)
            .setAddresses(vec!["psiber.net".into()])
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, ALICE)
            .setAddresses(vec!["203.0.113.7".into(), "203.0.113.7".into()])
            .get()
            .is_err());

        // A claim does not keep another account from the same domain.
        Wrapper::push_from(&chain, BOB).register(1, 2, 3, 4).get()?;
        Wrapper::push_from(&chain, BOB)
            .addDomain("psiber.net".into())
            .get()?;
        Wrapper::push_from(&chain, BOB)
            .addDomain("other.example".into())
            .get()?;
        chain.finish_block();

        let d = graphql(
            &chain,
            r#"query {
                provider(account: "alice") { cpuPrice netPrice storagePrice creditLimit addresses }
                domains(provider: "alice")
                claims(provider: "alice", domain: "psiber.net")
                no: claims(provider: "alice", domain: "other.example")
                claimants(domain: "psiber.net")
                providers(first: 10) { edges { node { account } } }
            }"#,
        );
        assert_eq!(d["provider"]["cpuPrice"], 10);
        assert_eq!(d["provider"]["netPrice"], 20);
        assert_eq!(d["provider"]["storagePrice"], 30);
        assert_eq!(d["provider"]["creditLimit"], 1000);
        assert_eq!(
            d["provider"]["addresses"],
            serde_json::json!(["203.0.113.7", "2001:db8::1"])
        );
        assert_eq!(d["domains"], serde_json::json!(["psiber.net"]));
        assert_eq!(d["claims"], true);
        assert_eq!(d["no"], false);
        assert_eq!(d["claimants"].as_array().unwrap().len(), 2);
        assert_eq!(d["providers"]["edges"].as_array().unwrap().len(), 2);

        // New prices replace the old at once and keep the addresses.
        Wrapper::push_from(&chain, ALICE)
            .register(11, 20, 30, 1000)
            .get()?;
        // The ninth domain is refused.
        for i in 0..7 {
            Wrapper::push_from(&chain, ALICE)
                .addDomain(format!("d{i}.example"))
                .get()?;
        }
        assert!(Wrapper::push_from(&chain, ALICE)
            .addDomain("d8.example".into())
            .get()
            .is_err());
        Wrapper::push_from(&chain, ALICE)
            .removeDomain("d0.example".into())
            .get()?;
        Wrapper::push_from(&chain, ALICE)
            .addDomain("d8.example".into())
            .get()?;
        chain.finish_block();
        let d = graphql(
            &chain,
            r#"query { provider(account: "alice") { cpuPrice addresses } }"#,
        );
        assert_eq!(d["provider"]["cpuPrice"], 11);
        assert_eq!(d["provider"]["addresses"].as_array().unwrap().len(), 2);

        // Leaving removes the provider and every claim it made; others stay.
        Wrapper::push_from(&chain, ALICE).unregister().get()?;
        assert!(Wrapper::push_from(&chain, ALICE)
            .unregister()
            .get()
            .is_err());
        chain.finish_block();
        let d = graphql(
            &chain,
            r#"query {
                provider(account: "alice") { cpuPrice }
                domains(provider: "alice")
                claimants(domain: "psiber.net")
            }"#,
        );
        assert!(d["provider"].is_null());
        assert_eq!(d["domains"], serde_json::json!([]));
        assert_eq!(d["claimants"], serde_json::json!(["bob"]));
        Ok(())
    }
}
