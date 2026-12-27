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
    // which host is the front page's, and redirects the name it replaced.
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

    /// THE HOST OF THE NETWORK'S NAME LEADS TO THE NETWORK'S FRONT PAGE, by
    /// the http service's own redirect (the path and the query are kept),
    /// and a name the network had leads to the name it has. On the base
    /// system the front page is the dock, `home`: where the network's bare
    /// name leads as well (the http service's `FRONT_PAGE_DEFAULT`).
    /// `sites` has no part in it: a name's account has no proxy there.
    /// (The fault: the name led to an app, `www`, that no network of the
    /// base system has.)
    #[psibase::test_case(packages("Branding"))]
    fn the_host_of_the_networks_name_is_redirected_to_the_front_page(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        // Where a request to `name`'s host is sent: the host and the rest.
        // The answer is a redirect a browser does not keep, 307 with
        // `Cache-Control: no-store`, and nothing else will do: a name the
        // network had leads to the name it has NOW, and a browser that
        // kept a permanent redirect would go on to where it led before.
        let sent = |chain: &psibase::Chain, name: &str| -> Vec<String> {
            let reply = chain
                .http(&HttpRequest {
                    host: format!("{name}.psibase.io"),
                    method: "GET".into(),
                    target: "/a/b?c=1".into(),
                    contentType: "".into(),
                    body: <Vec<u8>>::new().into(),
                    headers: Vec::new(),
                })
                .unwrap();
            let location = reply
                .headers
                .iter()
                .filter(|h| h.matches("Location"))
                .map(|h| {
                    let to = h.value.to_string_lossy().into_owned();
                    to.split_once("//")
                        .map(|(_, rest)| rest.to_string())
                        .unwrap_or(to)
                })
                .collect();
            let kept: Vec<String> = reply
                .headers
                .iter()
                .filter(|h| h.matches("Cache-Control"))
                .map(|h| h.value.to_string_lossy().into_owned())
                .collect();
            assert_eq!(
                (reply.status, kept),
                (307, vec!["no-store".to_string()]),
                "the answer of {name}'s host: its status and Cache-Control"
            );
            location
        };
        let to = |name: &str| vec![format!("{name}.psibase.io/a/b?c=1")];
        let proxy_in_sites = |chain: &psibase::Chain, name: &str| {
            chain
                .graphql::<serde_json::Value>(
                    account!("sites"),
                    &format!(r#"query {{ getConfig(account: "{name}") {{ proxy }} }}"#),
                )
                .unwrap()["data"]["getConfig"]["proxy"]
                .clone()
        };

        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed1".to_string())
            .get()?;
        chain.finish_block();
        assert_eq!(sent(&chain, "renamed1"), to("home"));
        assert_eq!(proxy_in_sites(&chain, "renamed1"), "");

        // Named again: the new name leads to the dock, the old name to the new.
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed2".to_string())
            .get()?;
        chain.finish_block();
        assert_eq!(sent(&chain, "renamed2"), to("home"));
        assert_eq!(sent(&chain, "renamed1"), to("renamed2"));
        assert_eq!(proxy_in_sites(&chain, "renamed2"), "");

        // Back to the name it had: that name leads to the dock again (not
        // round to the other), and the other leads to it.
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed1".to_string())
            .get()?;
        chain.finish_block();
        assert_eq!(sent(&chain, "renamed1"), to("home"));
        assert_eq!(sent(&chain, "renamed2"), to("renamed1"));
        Ok(())
    }

    /// WHETHER THE NETWORK HAS A LOGO IS ANSWERED AS DATA: a page asks
    /// `logo` before it asks for the logo's file, which answers "not
    /// found" on a network without one (an error in every page's console
    /// on every load, seen 2026-12-10). Empty: none; otherwise its path
    /// on this service's site.
    #[psibase::test_case(packages("Branding"))]
    fn whether_the_network_has_a_logo_is_answered_as_data(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        use psibase::services::sites::Wrapper as Sites;
        let logo = |chain: &psibase::Chain| {
            chain
                .graphql::<serde_json::Value>(Wrapper::SERVICE, "{ networkName logo }")
                .unwrap()["data"]["logo"]
                .clone()
        };
        let served = |chain: &psibase::Chain| {
            chain
                .get(Wrapper::SERVICE, "/network_logo")
                .map(|reply| reply.status)
                .unwrap_or(0)
        };
        assert_eq!(logo(&chain), "");
        assert_eq!(served(&chain), 404);
        // (As the plugin's `set_logo` stores it: a file of this account's site.)
        let png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        Sites::push_from(&chain, Wrapper::SERVICE)
            .storeSys(
                "/network_logo".to_string().into(),
                "image/png".into(),
                None,
                png,
            )
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(logo(&chain), "/network_logo");
        assert_eq!(served(&chain), 200);
        Sites::push_from(&chain, Wrapper::SERVICE)
            .remove("/network_logo".to_string().into())
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(logo(&chain), "");
        Ok(())
    }

    fn publish(chain: &psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push_from(chain, account!("alice"))
            .publishName()
            .get()
    }

    /// The name events the merkle service keeps of this chain's branding.
    fn name_events(chain: &psibase::Chain) -> Vec<crate::NameEvent> {
        let key: String = crate::NAME_KEY.iter().map(|b| format!("{b:02x}")).collect();
        let names: serde_json::Value = chain
            .graphql(
                account!("merkle"),
                &format!(
                    "query {{ events(emitter: \"branding\", key: \"{key}\") {{ block event }} }}"
                ),
            )
            .unwrap();
        let mut out = Vec::new();
        for name in names["data"]["events"].as_array().unwrap() {
            let block = name["block"].as_u64().unwrap();
            let all: serde_json::Value = chain
                .graphql(
                    account!("merkle"),
                    &format!("query {{ blockEvents(block: {block}) {{ emitter value }} }}"),
                )
                .unwrap();
            for event in all["data"]["blockEvents"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|event| event["emitter"] == "branding")
            {
                let text = event["value"].as_str().unwrap();
                let bytes: Vec<u8> = (0..text.len() / 2)
                    .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
                    .collect();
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
    fn the_name_is_emitted_when_set_and_again_only_after_a_week(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        assert_eq!(name_events(&chain), vec![]);
        // Never emitted: anyone may ask, once. The name is the default.
        publish(&chain)?;
        chain.finish_block();
        let first = name_events(&chain);
        assert_eq!(
            (first.len(), first[0].serial, first[0].name.as_str()),
            (1, 1, "psibase")
        );

        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed1".to_string())
            .get()?;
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
        chain.start_block_at(psibase::BlockTime::from_ticks(
            u32::try_from(events[1].time + crate::REPUBLISH_AFTER - 10).unwrap(),
        ));
        refused(&chain);
        chain.start_block_at(psibase::BlockTime::from_ticks(
            u32::try_from(events[1].time + crate::REPUBLISH_AFTER).unwrap(),
        ));
        publish(&chain)?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(
            (events.len(), events[2].serial, events[2].name.as_str()),
            (3, 3, "renamed1")
        );
        assert!(events[2].time >= events[1].time + crate::REPUBLISH_AFTER);
        refused(&chain);
        Ok(())
    }

    // THE NETWORK'S PROFILE IS ONE DOCUMENT, PROVEN BY ITS CONTENT ID. The
    // branding account sets a pjson document of at most 16 KiB; this
    // service stores it in the content store and the name event carries
    // its id (one raw chunk: 01 55 12 20 and the SHA-256 of the
    // document). A change is emitted at once; the same document again
    // emits nothing; from JSON text it is the same document; removing it
    // emits an event with no profile. The logo is stored for convenience
    // and proves nothing by itself.
    #[psibase::test_case(packages("Branding", "Merkle", "Ipfs"))]
    fn the_profiles_id_is_emitted_with_the_name(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        let id_of = |bytes: &[u8]| -> Vec<u8> {
            [&[1u8, 0x55, 0x12, 0x20][..], &psibase::sha256(bytes)[..]].concat()
        };
        let said = || -> Option<String> {
            let reply: serde_json::Value = chain
                .graphql(Wrapper::SERVICE, "query { networkProfile }")
                .unwrap();
            reply["data"]["networkProfile"].as_str().map(str::to_string)
        };
        // What the content store serves by an id (its own door: a GET of /ipfs/<id>).
        let served = |id: &str| -> Option<Vec<u8>> {
            let reply = chain.get(account!("ipfs"), &format!("/ipfs/{id}")).ok()?;
            (reply.status == 200).then(|| reply.body.clone())
        };
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed1".to_string())
            .get()?;
        chain.finish_block();
        assert_eq!(
            (name_events(&chain)[0].profile.clone(), said()),
            (vec![], None),
            "none is the default"
        );

        let text = r#"{"name":"Renamed One","description":"A network for tests","links":[{"label":"Home","url":"https://example.org"}]}"#;
        let document = psio::pjson_json::from_json(text).unwrap();
        // Refused: another account; bytes that are not pjson; more than 16 KiB; text that is not JSON.
        let set = |who: AccountNumber, document: &[u8]| {
            Wrapper::push_from(&chain, who)
                .setProfile(document.to_vec())
                .get()
        };
        assert!(set(account!("alice"), &document)
            .unwrap_err()
            .to_string()
            .contains("Only the 'branding' account"));
        assert!(set(Wrapper::SERVICE, b"\xff\xfe not a frame")
            .unwrap_err()
            .to_string()
            .contains("a pjson document"));
        let large = psio::pjson_json::from_json(&format!(
            "{{\"about\":\"{}\"}}",
            "x".repeat(crate::MAX_PROFILE)
        ))
        .unwrap();
        assert!(set(Wrapper::SERVICE, &large)
            .unwrap_err()
            .to_string()
            .contains("at most 16 KiB"));
        assert!(Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setProfileJson("{not json".to_string())
            .get()
            .unwrap_err()
            .to_string()
            .contains("not JSON text"));
        assert_eq!(said(), None);

        set(Wrapper::SERVICE, &document)?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(
            (
                events.len(),
                events[1].serial,
                events[1].name.as_str(),
                events[1].profile.clone()
            ),
            (2, 2, "renamed1", id_of(&document))
        );
        // The document is in the content store under the id said, as it was given.
        let id = said().expect("the profile's id");
        assert!(id.starts_with("bafkrei") && id.len() == 59, "{id}");
        assert_eq!(served(&id), Some(document.clone()));
        // The same again, as bytes and as the JSON text it was made from: nothing is emitted.
        set(Wrapper::SERVICE, &document)?;
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setProfileJson(text.to_string())
            .get()?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 2);

        // THE LOGO: a PNG, JPEG or WebP image of at most 32 KiB, stored, its
        // id answered; nothing is emitted for it. The document names it.
        let image = [&[0x89u8, b'P', b'N', b'G'][..], b" a small picture"].concat();
        let logo = |who: AccountNumber, image: &[u8]| {
            Wrapper::push_from(&chain, who)
                .setLogo(image.to_vec())
                .get()
        };
        assert!(logo(account!("alice"), &image)
            .unwrap_err()
            .to_string()
            .contains("Only the 'branding' account"));
        assert!(logo(Wrapper::SERVICE, b"<svg/>")
            .unwrap_err()
            .to_string()
            .contains("a PNG, JPEG or WebP image"));
        assert!(logo(
            Wrapper::SERVICE,
            &[&image[..], &vec![0u8; crate::MAX_LOGO][..]].concat()
        )
        .unwrap_err()
        .to_string()
        .contains("at most 32 KiB"));
        let icon = logo(Wrapper::SERVICE, &image)?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 2, "a logo alone proves nothing");
        assert_eq!(served(&icon), Some(image.clone()));
        let with_icon = format!(r#"{{"name":"Renamed One","icon":"{icon}"}}"#);
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setProfileJson(with_icon.clone())
            .get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(
            (events.len(), events[2].profile.clone()),
            (3, id_of(&psio::pjson_json::from_json(&with_icon).unwrap()))
        );

        // A later name carries the profile; removing it emits an event with none.
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .setNetworkName("renamed2".to_string())
            .get()?;
        chain.finish_block();
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .removeProfile()
            .get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(events.len(), 5);
        assert_eq!(
            (events[3].name.as_str(), events[3].profile.clone()),
            ("renamed2", events[2].profile.clone())
        );
        assert_eq!(
            (events[4].serial, events[4].profile.clone(), said()),
            (5, vec![], None)
        );
        Wrapper::push_from(&chain, Wrapper::SERVICE)
            .removeProfile()
            .get()?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 5);
        assert!(Wrapper::push_from(&chain, account!("alice"))
            .removeProfile()
            .get()
            .unwrap_err()
            .to_string()
            .contains("Only the 'branding' account"));
        Ok(())
    }
}
