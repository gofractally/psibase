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

    // WHAT THE NETWORK SAYS OF ITSELF GOES OUT WITH ITS NAME: one line of
    // plain text, at most 80 characters, set by the branding account. A
    // change emits the name event again, at once, with the description
    // in it; the same text again emits nothing; the empty text removes
    // it. A later name carries the description that is set.
    #[psibase::test_case(packages("Branding", "Merkle"))]
    fn the_description_is_emitted_with_the_name(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        let describe = |who: AccountNumber, text: &str| Wrapper::push_from(&chain, who).setDescription(text.to_string()).get();
        let said = || -> String {
            let reply: serde_json::Value = chain.graphql(Wrapper::SERVICE, "query { networkDescription }").unwrap();
            reply["data"]["networkDescription"].as_str().unwrap().to_string()
        };
        Wrapper::push_from(&chain, Wrapper::SERVICE).setNetworkName("renamed1".to_string()).get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[0].description.as_str(), said().as_str()), (1, "", ""), "none is the default");

        // Refused: another account; more than 80 characters; a second line.
        assert!(describe(account!("alice"), "mine").unwrap_err().to_string().contains("Only the 'branding' account"));
        for bad in ["x".repeat(81), "two\nlines".to_string()] {
            assert!(describe(Wrapper::SERVICE, &bad).unwrap_err().to_string().contains("one line of plain text, at most 80 characters"), "{bad}");
        }
        // Eighty characters, counted as characters, not bytes.
        let eighty = "é".repeat(80);
        describe(Wrapper::SERVICE, &eighty)?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[1].serial, events[1].name.as_str(), events[1].description.as_str()), (2, 2, "renamed1", eighty.as_str()));
        assert_eq!(said(), eighty);
        // The same again: nothing is emitted.
        describe(Wrapper::SERVICE, &eighty)?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 2);
        // A later name carries it; the empty text removes it.
        Wrapper::push_from(&chain, Wrapper::SERVICE).setNetworkName("renamed2".to_string()).get()?;
        chain.finish_block();
        describe(Wrapper::SERVICE, "")?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(events.len(), 4);
        assert_eq!((events[2].name.as_str(), events[2].description.as_str()), ("renamed2", eighty.as_str()));
        assert_eq!((events[3].serial, events[3].name.as_str(), events[3].description.as_str(), said().as_str()), (4, "renamed2", "", ""));
        Ok(())
    }

    // THE NETWORK'S LOGO IS PROVEN BY ITS HASH: the branding account sets
    // an image of at most 32 KiB (PNG, JPEG or WebP), which this service
    // stores on its own site, and the name event carries the image's
    // SHA-256. A change is emitted at once; the same image again emits
    // nothing; removing it emits an event with no logo.
    #[psibase::test_case(packages("Branding", "Merkle"))]
    fn the_logos_hash_is_emitted_with_the_name(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        let set = |who: AccountNumber, kind: &str, image: &[u8]| Wrapper::push_from(&chain, who).setLogo(kind.to_string(), image.to_vec()).get();
        let said = || -> Option<String> {
            let reply: serde_json::Value = chain.graphql(Wrapper::SERVICE, "query { networkLogo }").unwrap();
            reply["data"]["networkLogo"].as_str().map(str::to_string)
        };
        let hex = |hash: &psibase::Checksum256| -> String { hash.iter().map(|b| format!("{b:02x}")).collect() };
        Wrapper::push_from(&chain, Wrapper::SERVICE).setNetworkName("renamed1".to_string()).get()?;
        chain.finish_block();
        assert_eq!((name_events(&chain)[0].logo, said()), (None, None), "none is the default");

        // Refused: another account; not an image of the three kinds; none; more than 32 KiB.
        let image = b"\x89PNG a small picture".to_vec();
        assert!(set(account!("alice"), "image/png", &image).unwrap_err().to_string().contains("Only the 'branding' account"));
        assert!(set(Wrapper::SERVICE, "image/gif", &image).unwrap_err().to_string().contains("a PNG, JPEG or WebP image"));
        assert!(set(Wrapper::SERVICE, "text/html", &image).unwrap_err().to_string().contains("a PNG, JPEG or WebP image"));
        assert!(set(Wrapper::SERVICE, "image/png", &[]).unwrap_err().to_string().contains("at most 32 KiB"));
        assert!(set(Wrapper::SERVICE, "image/png", &vec![7u8; crate::MAX_LOGO + 1]).unwrap_err().to_string().contains("at most 32 KiB"));
        assert_eq!(said(), None);

        set(Wrapper::SERVICE, "image/png", &image)?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[1].serial, events[1].name.as_str(), events[1].logo), (2, 2, "renamed1", Some(psibase::sha256(&image))));
        assert_eq!(said(), Some(hex(&psibase::sha256(&image))));
        // The same image again: nothing is emitted. Exactly 32 KiB: taken.
        set(Wrapper::SERVICE, "image/png", &image)?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 2);
        let largest = vec![7u8; crate::MAX_LOGO];
        set(Wrapper::SERVICE, "image/webp", &largest)?;
        chain.finish_block();
        assert_eq!(name_events(&chain)[2].logo, Some(psibase::sha256(&largest)));
        // Removed: an event with no logo; removed again: nothing.
        Wrapper::push_from(&chain, Wrapper::SERVICE).removeLogo().get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[3].logo, said()), (4, None, None));
        Wrapper::push_from(&chain, Wrapper::SERVICE).removeLogo().get()?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 4);
        assert!(Wrapper::push_from(&chain, account!("alice")).removeLogo().get().unwrap_err().to_string().contains("Only the 'branding' account"));
        Ok(())
    }
}
