#[cfg(test)]
mod tests {
    use crate::Wrapper;
    use psibase::*;

    #[psibase::test_case(packages("Branding"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    // Naming the network, and naming it again, is something the branding
    // service can do with the authority it has: it tells the HTTP service
    // which host is the home page's, and redirects the name it replaced.
    #[psibase::test_case(packages("Branding"))]
    fn the_network_can_be_named_and_renamed(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed1".to_string())
            .get()?;
        chain.finish_block();
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed2".to_string())
            .get()?;
        chain.finish_block();
        // Back to a name it had: its redirect is cleared
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed1".to_string())
            .get()?;
        Ok(())
    }

    fn publish(chain: &psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push_from(chain, account!("alice")).publishName().get()
    }

    /// The name events the merkle service keeps of this chain's branding.
    fn name_events(chain: &psibase::Chain) -> Vec<crate::NameEvent> {
        let key: String = crate::NAME_KEY.iter().map(|b| format!("{b:02x}")).collect();
        let names: serde_json::Value = chain.graphql(account!("merkle"), &format!("query {{ events(emitter: \"branding\", key: \"{key}\") {{ block event }} }}")).unwrap();
        let mut out = Vec::new();
        for name in names["data"]["events"].as_array().unwrap() {
            let block = name["block"].as_u64().unwrap();
            let all: serde_json::Value = chain.graphql(account!("merkle"), &format!("query {{ blockEvents(block: {block}) {{ emitter value }} }}")).unwrap();
            for event in all["data"]["blockEvents"].as_array().unwrap().iter().filter(|event| event["emitter"] == "branding") {
                let text = event["value"].as_str().unwrap();
                let bytes: Vec<u8> = (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect();
                out.push(psio::from_pssz(&bytes).unwrap());
            }
        }
        out
    }

    // THE NAME IS A MERKLE EVENT:
    // emitted when the name is set, with a serial from 1 and the block's
    // time; and again on request, by anyone, but only once seven days
    // have passed since the last one.
    #[psibase::test_case(packages("Branding", "Merkle"))]
    fn the_name_is_emitted_when_set_and_again_only_after_a_week(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        assert_eq!(name_events(&chain), vec![]);
        // Never emitted: anyone may ask, once. The name is the default.
        publish(&chain)?;
        chain.finish_block();
        let first = name_events(&chain);
        assert_eq!((first.len(), first[0].serial, first[0].name.as_str()), (1, 1, "psibase"));

        Wrapper::push_from(&chain, Wrapper::SERVICE).setNetworkName("renamed1".to_string()).get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(events.len(), 2);
        assert_eq!((events[1].serial, events[1].name.as_str()), (2, "renamed1"));
        assert!(events[1].time >= events[0].time);

        // Not at will.
        let refused = |chain: &psibase::Chain| {
            let error = publish(chain).unwrap_err().to_string();
            assert!(error.contains("the name was emitted less than seven days ago, and the producers have not changed since"), "{error}");
        };
        refused(&chain);
        // Ten seconds short of seven days; then seven days.
        chain.start_block_at(psibase::TimePointUSec::from_ticks((events[1].time + crate::REPUBLISH_AFTER - 10) * 1_000_000));
        refused(&chain);
        chain.start_block_at(psibase::TimePointUSec::from_ticks((events[1].time + crate::REPUBLISH_AFTER) * 1_000_000));
        publish(&chain)?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[2].serial, events[2].name.as_str()), (3, 3, "renamed1"));
        assert!(events[2].time >= events[1].time + crate::REPUBLISH_AFTER);
        refused(&chain);
        Ok(())
    }
}
