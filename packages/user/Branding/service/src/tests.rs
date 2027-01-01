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

    // ---- what is sent to this service's queries, held in two files -------
    //
    // `../../schema.bin` is the schema this service publishes at
    // `GET /pql-schema`: what a page's or a plugin's queries are prepared
    // against.
    //
    // `../tests/vectors/branding-pql.json` has one case for each text that
    // anything in the tree sends to this service's queries, and for each
    // way it is posted: the whole answer of `/graphql`, the request the
    // node's compiler makes of the text, and the answer of `/pql` to that
    // request; on a chain where nothing was set and on the same chain once
    // a name, a logo and a profile are set. And one text that the schema
    // does not have (`refused`), with the status it is answered with. The
    // file says of itself what each member is (`rule`).
    //
    // A run with PSIO_WRITE_FIXTURES=1 in its environment writes the bytes
    // from the service and FAILS (a run that writes is no run that
    // passes); every other run compares and writes nothing. A test module
    // ends at its first failed test, so each of the two tests that write
    // is named alone for its writing run: the schema's, then the cases'.

    /// The two files, where they are in the source tree.
    const HELD_SCHEMA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../schema.bin");
    const HELD_QUERIES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/vectors/branding-pql.json"
    );

    fn writing() -> bool {
        std::env::var("PSIO_WRITE_FIXTURES").is_ok_and(|asked| asked == "1")
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Held {
        about: String,
        rule: Vec<String>,
        chain: HeldChain,
        cases: Vec<HeldCase>,
        refused: Vec<HeldRefused>,
    }

    /// What is set on the chain before the `set` half of each case.
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HeldChain {
        /// The network's name (`setNetworkName`).
        name: String,
        /// The picture stored as `/network_logo` of this service's site,
        /// as the plugin's `set_logo` stores one: its bytes, in hex.
        logo: String,
        /// The profile document, as JSON text (`setProfileJson`).
        profile: String,
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HeldCase {
        /// Who sends the text.
        shape: String,
        /// The text, byte for byte as it is sent.
        query: String,
        /// The content type it is posted with.
        #[serde(rename = "as")]
        posted_as: String,
        /// The body the node's compiler posts to `/pql` for the text
        /// ([hex_lines]). Nothing: the text asks about the schema, and is
        /// answered from the schema without the service being asked.
        #[serde(default)]
        request: Option<Vec<String>>,
        unset: HeldAnswer,
        set: HeldAnswer,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gated: Option<HeldStatus>,
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HeldAnswer {
        /// The whole answer of `/graphql`.
        json: serde_json::Value,
        /// The whole answer of `/pql` to `request` ([hex_lines]).
        #[serde(default)]
        answer: Option<Vec<String>>,
    }

    /// The status of the answer of `/graphql` on a node that makes
    /// visitors sign in: to a guest's token, and to no token. Where the
    /// case has a `request`, the guest is answered its `unset.json` too.
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HeldStatus {
        guest: u16,
        nobody: u16,
    }

    /// A text the schema does not have, and the status of its answer.
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct HeldRefused {
        /// Who would send the text.
        shape: String,
        /// The text.
        query: String,
        /// The content type it is posted with.
        #[serde(rename = "as")]
        posted_as: String,
        /// The status of the answer of `/graphql`.
        status: u16,
    }

    fn held() -> Held {
        let text = std::fs::read_to_string(HELD_QUERIES)
            .unwrap_or_else(|error| panic!("{HELD_QUERIES}: {error}"));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{HELD_QUERIES}: {error}"))
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Bytes as the file holds a request and an answer: in hex, 32 bytes
    /// to a line (an answer with the profile's id is 75 bytes, and the
    /// file keeps to lines a person reads). The value is the lines joined.
    fn hex_lines(bytes: &[u8]) -> Vec<String> {
        bytes.chunks(32).map(hex).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len() % 2 == 0, "hex of whole bytes: {text}");
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// A text as it is posted with the content type `posted_as`.
    fn body_as(query: &str, posted_as: &str) -> HttpBody {
        match posted_as {
            "application/graphql" => HttpBody::graphql(query),
            "application/json" => {
                HttpBody::json(&serde_json::json!({ "query": query }).to_string())
            }
            other => panic!("{query}: posted as {other}"),
        }
    }

    /// The case's text as its sender posts it.
    fn body_of(case: &HeldCase) -> HttpBody {
        body_as(&case.query, &case.posted_as)
    }

    /// The case's text posted to `/graphql` of this service's own host as
    /// `token` (none: as nobody): the whole answer.
    fn posted(chain: &psibase::Chain, case: &HeldCase, token: &str) -> HttpReply {
        chain
            .post_auth(Wrapper::SERVICE, "/graphql", body_of(case), token)
            .unwrap_or_else(|error| panic!("{}: {error}", case.query))
    }

    /// `body` posted to this service's `/graphql` through another app's
    /// own host, as a page of that app posts it (a page may ask no other
    /// app's host itself).
    fn through_another_app(chain: &psibase::Chain, body: HttpBody) -> HttpReply {
        chain
            .http(&HttpRequest {
                host: "accounts.psibase.io".into(),
                method: "POST".into(),
                target: format!("/proxy/{}/graphql", Wrapper::SERVICE).into(),
                contentType: body.contentType,
                body: body.body,
                headers: Vec::new(),
            })
            .unwrap_or_else(|error| panic!("through another app's host: {error}"))
    }

    /// An answer's body where it is JSON (null where it is not).
    fn json_of(reply: &HttpReply) -> serde_json::Value {
        serde_json::from_slice(&reply.body).unwrap_or(serde_json::Value::Null)
    }

    /// `GET /pql-schema` of this service as `token` (none: as nobody).
    fn schema_door(chain: &psibase::Chain, token: &str) -> HttpReply {
        chain
            .get_auth(Wrapper::SERVICE, "/pql-schema", token)
            .unwrap()
    }

    /// The origins whose pages may read `reply` (every
    /// `Access-Control-Allow-Origin` of it).
    fn allowed_origins(reply: &HttpReply) -> Vec<String> {
        reply
            .headers
            .iter()
            .filter(|h| h.matches("Access-Control-Allow-Origin"))
            .map(|h| String::from_utf8_lossy(h.value.as_bytes()).into_owned())
            .collect()
    }

    /// The content type the node posts a compiled request with, to the
    /// `/pql` of the service whose text it compiled (the http service).
    const AS_THE_NODE: &str = "application/octet-stream";
    /// The content type the host in the browser posts one with (its
    /// `PQL`, Supervisor/ui/src/host/door.ts).
    const AS_THE_BROWSER_HOST: &str = "application/x-pql";

    /// `POST /pql` of this service, with the content type `posted_as`,
    /// as `token` (none: as nobody).
    fn pql_door(chain: &psibase::Chain, request: &[u8], posted_as: &str, token: &str) -> HttpReply {
        chain
            .post_auth(
                Wrapper::SERVICE,
                "/pql",
                HttpBody {
                    contentType: posted_as.into(),
                    body: request.to_vec().into(),
                },
                token,
            )
            .unwrap()
    }

    /// What the node's compiler of query text answers (`http+2`, action
    /// `compile`: packages/system/HttpServer, GraphqlProxy.hpp).
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct Compiled {
        /// The bytes it was given are no schema.
        no_schema: bool,
        /// The answer, where the service is asked nothing: a question
        /// about the schema, or a text that does not compile.
        reply: Option<HttpReply>,
        /// Otherwise the body to post to the service's `/pql`.
        request: Vec<u8>,
        /// (What its other action reads the answer with.)
        reader: Vec<u8>,
        /// `reply` says that the text is not of the schema.
        not_in_schema: bool,
    }

    /// The case's text, compiled against `schema` by the node's own
    /// compiler: the service the http service asks for every text that is
    /// posted to the `/graphql` of a service that publishes a schema. Its
    /// action is a function of its arguments, and is run here as a query.
    fn node_compiles(chain: &psibase::Chain, schema: &[u8], case: &HeldCase) -> Compiled {
        let body = body_of(case);
        let request = HttpRequest {
            host: format!("{}.psibase.io", Wrapper::SERVICE),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: body.contentType,
            body: body.body,
            headers: Vec::new(),
        };
        let trace = chain.run_action(
            RunMode::RPC,
            false,
            Action {
                sender: Wrapper::SERVICE,
                service: account!("http+2"),
                method: method!("compile"),
                rawData: psio::to_pssz(&(schema.to_vec(), request)).into(),
            },
        );
        assert!(
            trace.error.is_none(),
            "{}: the node's compiler: {:?}",
            case.query,
            trace.error_text()
        );
        psio::from_pssz(&trace.action_traces[0].raw_retval).unwrap_or_else(|error| {
            panic!("{}: what the node's compiler answered: {error}", case.query)
        })
    }

    /// Sets what the file's `chain` says: the name, the logo, the profile.
    fn set_the_three(chain: &psibase::Chain, to: &HeldChain) -> Result<(), psibase::Error> {
        use psibase::services::sites::Wrapper as Sites;
        Wrapper::push_from(chain, Wrapper::SERVICE)
            .setNetworkName(to.name.clone())
            .get()?;
        Sites::push_from(chain, Wrapper::SERVICE)
            .storeSys(
                "/network_logo".to_string().into(),
                "image/png".into(),
                None,
                unhex(&to.logo),
            )
            .get()?;
        Wrapper::push_from(chain, Wrapper::SERVICE)
            .setProfileJson(to.profile.clone())
            .get()?;
        chain.finish_block();
        chain.start_block();
        Ok(())
    }

    /// THE SCHEMA FILE IS THE SCHEMA THIS SERVICE PUBLISHES, byte for
    /// byte: what `GET /pql-schema` answers, which a page's or a plugin's
    /// queries are prepared against when it is built. The answer can be
    /// read by a page of another of the network's origins (the supervisor
    /// asks from its own). And what the service says of its fields, which
    /// is not in those bytes, is in the schema's text the package carries.
    ///
    /// Faults it catches: a field added, renamed, retyped or taken away
    /// without the file; a field that may be null made one that may not,
    /// or the other way; an answer with no `Access-Control-Allow-Origin`;
    /// a field's description lost from the text.
    #[psibase::test_case(packages("Branding"))]
    fn the_schema_file_is_the_schema_the_service_publishes(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let reply = schema_door(&chain, "");
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (200, "application/octet-stream")
        );
        assert_eq!(
            allowed_origins(&reply),
            ["*"],
            "who may read the schema from another origin"
        );
        let mut schema = psio::graphql::GqlSchema::from_bytes(&reply.body).expect("a schema");

        // The descriptions: in the text, and the text is of this schema.
        let text = Wrapper::query_sdl().expect("the service names its query root");
        schema.describe(&text).expect("the text is of the schema");
        assert_eq!(psio::graphql::to_sdl(&schema), text);
        for said in [
            "The content id of the network's profile document",
            "Where the network's logo is served on this service's own site",
        ] {
            assert!(
                text.contains(said),
                "the schema's text lacks: {said}\n{text}"
            );
        }

        if writing() {
            std::fs::write(HELD_SCHEMA, &reply.body).unwrap();
            panic!("PSIO_WRITE_FIXTURES=1: wrote {HELD_SCHEMA}; run again without it to compare");
        }
        let file = std::fs::read(HELD_SCHEMA).unwrap_or_else(|error| {
            panic!("{HELD_SCHEMA}: {error} (a run with PSIO_WRITE_FIXTURES=1 writes it)")
        });
        assert!(
            file == reply.body,
            "the service publishes a schema of {} bytes ({}) and the file has {} ({}): \
             a run with PSIO_WRITE_FIXTURES=1 writes the file, and every page and plugin \
             prepared against it is then prepared again",
            reply.body.len(),
            hex(&reply.body),
            file.len(),
            hex(&file)
        );
        Ok(())
    }

    /// What one case gave on one chain.
    struct Asked {
        /// The body the node's compiler posts to `/pql`; nothing: the
        /// text asks about the schema and the service is not asked.
        request: Option<Vec<u8>>,
        /// The answer of `/pql` to it.
        answer: Option<Vec<u8>>,
        /// What is not as it must be.
        differ: Vec<String>,
    }

    /// One case on one chain, every way it is answered: the text posted to
    /// `/graphql`, at this service's host and through another app's, with
    /// the answer's type and who may read it from another origin; the
    /// text compiled by the node's compiler and by the compiler a
    /// terminal's host has (psio's, in Rust); the compiled request posted
    /// to `/pql`, and its answer read back as JSON.
    fn ask(
        chain: &psibase::Chain,
        schema_bytes: &[u8],
        case: &HeldCase,
        expected: &HeldAnswer,
        which: &str,
    ) -> Asked {
        let name = format!("{} as {} ({which})", case.query, case.posted_as);
        let mut differ = Vec::new();
        let schema = psio::graphql::GqlSchema::from_bytes(schema_bytes).expect("a schema");
        let handlers = psibase::schema_handlers();
        let none = psio::graphql::Variables::new();

        // The text, posted as its sender posts it: at this service's own
        // host, and through another app's.
        let direct = posted(chain, case, "");
        let through = through_another_app(chain, body_of(case));
        let asked = [
            ("/graphql", &direct),
            ("/graphql through another app's host", &through),
        ];
        // Who may read the answer, and its type. A page of another origin
        // asks at this service's host (the supervisor's frame asks the
        // network's name from its own), and a browser hands it the answer
        // only where the answer allows its origin. Through its own app's
        // host a page asks its own origin, and only the type is held.
        if allowed_origins(&direct) != ["*"] {
            differ.push(format!(
                "{name}: /graphql: the origins whose pages may read the answer are {:?}; \
                 they must be every origin (`*`)",
                allowed_origins(&direct)
            ));
        }
        for (what, reply) in asked {
            if reply.contentType != "application/json" {
                differ.push(format!(
                    "{name}: {what}: the answer's type is `{}`; it must be `application/json`",
                    reply.contentType
                ));
            }
        }
        let mut differs = |what: &str, got: String| {
            differ.push(format!(
                "{name}: {what}: {got}; the file: {}",
                expected.json
            ))
        };
        for (what, reply) in asked {
            let json = json_of(reply);
            if (reply.status, &json) != (200, &expected.json) {
                differs(what, format!("status {}, {json}", reply.status));
            }
        }

        let compiled = node_compiles(chain, schema_bytes, case);
        assert!(
            !compiled.no_schema,
            "{name}: the node's compiler read no schema"
        );
        if psio::graphql::is_introspection(&case.query) {
            // A question about the schema: answered from the schema, by
            // the node's compiler and by psio's, and nothing is posted.
            let said = compiled.reply.as_ref().map(|reply| {
                serde_json::from_slice(&reply.body).unwrap_or(serde_json::Value::Null)
            });
            if said.as_ref() != Some(&expected.json) || !compiled.request.is_empty() {
                differs(
                    "the node's compiler, of a question about the schema",
                    format!("{said:?}, a request of {} bytes", compiled.request.len()),
                );
            }
            let own = psio::graphql::introspect(&schema, &case.query, &none);
            if serde_json::from_str::<serde_json::Value>(&own)
                .ok()
                .as_ref()
                != Some(&expected.json)
            {
                differs("psio's answer from the schema", own);
            }
            return Asked {
                request: None,
                answer: None,
                differ,
            };
        }

        if let Some(reply) = &compiled.reply {
            differs(
                "the node's compiler did not compile it",
                String::from_utf8_lossy(&reply.body).into_owned(),
            );
            return Asked {
                request: None,
                answer: None,
                differ,
            };
        }
        // The same request from the other compiler of the tree.
        let query = psio::graphql::Query::new(&schema, &case.query, None, &none, Some(&handlers))
            .unwrap_or_else(|error| panic!("{name}: psio's compiler: {error}"));
        let own = psio::graphql::service::request(&query)
            .unwrap_or_else(|error| panic!("{name}: psio's request: {error}"));
        if own != compiled.request {
            differs(
                "psio's compiler makes another request than the node's",
                format!("{} and {}", hex(&own), hex(&compiled.request)),
            );
        }

        // The request, posted; and its answer, read back.
        let reply = pql_door(chain, &compiled.request, AS_THE_NODE, "");
        if (reply.status, reply.contentType.as_str()) != (200, "application/octet-stream") {
            differs(
                "/pql",
                format!("status {}, {}", reply.status, reply.contentType),
            );
        }
        // Whoever posts it: the host in the browser names another type.
        let again = pql_door(chain, &compiled.request, AS_THE_BROWSER_HOST, "");
        if (again.status, &again.body) != (reply.status, &reply.body) {
            differs(
                "/pql, posted as the host in the browser posts it",
                format!("status {}, {}", again.status, hex(&again.body)),
            );
        }
        match query.response_json_as(&schema, Some(&handlers), &reply.body, true) {
            Ok(read) => {
                if serde_json::from_str::<serde_json::Value>(&read)
                    .ok()
                    .as_ref()
                    != Some(&expected.json)
                {
                    differs("the answer of /pql, read", read);
                }
            }
            Err(error) => differs("the answer of /pql cannot be read", error),
        }
        Asked {
            request: Some(compiled.request),
            answer: Some(reply.body),
            differ,
        }
    }

    /// EVERY TEXT THAT IS SENT TO THIS SERVICE'S QUERIES IS ANSWERED AS
    /// THE FILE SAYS, with no name, no logo and no profile set and with
    /// all three set: the whole answer of `/graphql`, which the node
    /// gives by compiling the text against the schema this service
    /// publishes, asked at this service's host and through another app's
    /// host (`/proxy/`, as a page asks), of type `application/json` both
    /// ways, and at this service's host readable by a page of any origin
    /// (`Access-Control-Allow-Origin: *`); the request the node's compiler
    /// makes, byte for byte, which is also the request psio's compiler
    /// makes; and the answer of `/pql` to it, byte for byte, which reads
    /// back as the same JSON.
    /// Every case is asked before anything is judged, and all that differ
    /// are said together; what the answers SAY is judged before any byte
    /// is compared or written.
    ///
    /// Faults it catches: a field renamed, retyped or gone; a field that
    /// answers a null where it answered a value, or a value where it
    /// answered a null; a text that is refused; a way of posting (the
    /// text as the body, or in a JSON object) that is no longer read; a
    /// text answered at this service's host and not through another's; an
    /// answer a page of another origin may not read (the header the
    /// service gives its prepared answer, lost on the way), or of another
    /// type than JSON; a request or an answer changed by one byte (a
    /// field moved in the root, a type widened); the two compilers of the
    /// tree apart.
    #[psibase::test_case(packages("Branding", "Merkle", "Ipfs"))]
    fn every_text_sent_to_the_queries_is_answered_as_the_file_says(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let mut held = held();
        assert!(!held.cases.is_empty(), "{HELD_QUERIES} has no case");
        assert!(
            chain
                .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2")))
                .unwrap()
                .is_some_and(|row| row.codeHash != [0u8; 32]),
            "this test needs the node's compiler of query text (http+2)"
        );
        let schema = schema_door(&chain, "");
        assert_eq!(schema.status, 200, "GET /pql-schema");

        let unset: Vec<Asked> = held
            .cases
            .iter()
            .map(|case| ask(&chain, &schema.body, case, &case.unset, "unset"))
            .collect();
        set_the_three(&chain, &held.chain)?;
        let set: Vec<Asked> = held
            .cases
            .iter()
            .map(|case| ask(&chain, &schema.body, case, &case.set, "set"))
            .collect();

        // What the answers say.
        let mut differ: Vec<String> = Vec::new();
        for (case, (unset, set)) in held.cases.iter().zip(unset.iter().zip(&set)) {
            differ.extend(unset.differ.iter().cloned());
            differ.extend(set.differ.iter().cloned());
            // A request is made of the text and the schema, and of nothing on the chain.
            if unset.request != set.request {
                differ.push(format!("{}: two requests for one text", case.query));
            }
        }
        assert!(differ.is_empty(), "{}", differ.join("\n"));

        // The bytes.
        let bytes = |of: &Option<Vec<u8>>| of.as_deref().map(hex_lines);
        if writing() {
            for (case, (unset, set)) in held.cases.iter_mut().zip(unset.iter().zip(&set)) {
                case.request = bytes(&unset.request);
                case.unset.answer = bytes(&unset.answer);
                case.set.answer = bytes(&set.answer);
            }
            let mut text = serde_json::to_string_pretty(&held).unwrap();
            text.push('\n');
            std::fs::write(HELD_QUERIES, text).unwrap();
            panic!("PSIO_WRITE_FIXTURES=1: wrote {HELD_QUERIES}; run again without it to compare");
        }
        for (case, (unset, set)) in held.cases.iter().zip(unset.iter().zip(&set)) {
            for (what, file, made) in [
                ("request", &case.request, bytes(&unset.request)),
                ("unset.answer", &case.unset.answer, bytes(&unset.answer)),
                ("set.answer", &case.set.answer, bytes(&set.answer)),
            ] {
                if *file != made {
                    differ.push(format!(
                        "{} as {}: {what}: {made:?}; the file: {file:?}",
                        case.query, case.posted_as
                    ));
                }
            }
        }
        assert!(
            differ.is_empty(),
            "{}\n(a run with PSIO_WRITE_FIXTURES=1 writes the bytes into the file)",
            differ.join("\n")
        );
        Ok(())
    }

    /// A TEXT THE SCHEMA DOES NOT HAVE IS REFUSED IN THE ANSWER, NOT BY
    /// THE STATUS: the answer has the file's status (200), its body is a
    /// JSON object whose `errors` is a list that is not empty, and it has
    /// no value for `data` (no member, or null); at this service's host
    /// and through another app's. A page built against a newer service
    /// than the chain's sends such a text, and every page that asks this
    /// service tells "refused" by `errors` and "could not be asked" by
    /// the status. The words of the errors are the compiler's and are not
    /// held.
    ///
    /// Faults it catches: a refusal answered with another status (a page
    /// would say the service could not be asked); a refusal with no
    /// `errors`, or with a value for `data` (a page would take it for an
    /// answer).
    #[psibase::test_case(packages("Branding"))]
    fn a_text_the_schema_does_not_have_is_refused_in_the_answer(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let held = held();
        assert!(
            !held.refused.is_empty(),
            "{HELD_QUERIES} has no text in `refused`"
        );
        for text in &held.refused {
            let body = || body_as(&text.query, &text.posted_as);
            let direct = chain.post(Wrapper::SERVICE, "/graphql", body())?;
            let through = through_another_app(&chain, body());
            for (what, reply) in [
                ("at this service's host", &direct),
                ("through another app's host", &through),
            ] {
                let said = json_of(reply);
                let errors = said
                    .get("errors")
                    .and_then(|errors| errors.as_array())
                    .map_or(0, |errors| errors.len());
                let data = said.get("data").filter(|data| !data.is_null());
                assert!(
                    reply.status == text.status && errors > 0 && data.is_none(),
                    "{} {what}: status {}, {}; the file: status {}, and the rule: `errors` \
                     not empty and no value for `data`",
                    text.query,
                    reply.status,
                    String::from_utf8_lossy(&reply.body),
                    text.status
                );
            }
        }
        Ok(())
    }

    // ---- a text is answered whatever its sender adds to the request ------
    //
    // The node answers a text by compiling it against the schema this
    // service publishes. It asks the service for that schema when the
    // first text comes, and keeps what it was answered. Two things a
    // sender adds must not change what a text is answered: a header of
    // its own (`If-None-Match`, a sender's condition on its request), and
    // a parameter on the content type (`; charset=utf-8`, which many
    // clients add to JSON).
    //
    // (gofractally/psibase#3723. The schema was asked with the sender's
    // headers; to `If-None-Match: *` the service said "not modified" and
    // sent no body; the node kept "no schema", and that text and every
    // text after it was answered "not found". And a content type was
    // compared whole, so JSON sent with a charset was no query.)
    //
    // Each of the three tests has a chain of its own, so the text it
    // sends first is the first text that chain's node is sent.

    /// What `{ networkName }` is answered on a chain where no name was
    /// set: the service holds no name and says its default, `psibase`.
    fn the_name_where_none_was_set() -> serde_json::Value {
        serde_json::json!({ "data": { "networkName": "psibase" } })
    }

    /// `body` posted to this service's `/graphql` with the content type
    /// `posted_as` and the sender's own `headers`.
    fn posted_with(
        chain: &psibase::Chain,
        posted_as: &str,
        body: &str,
        headers: Vec<HttpHeader>,
    ) -> HttpReply {
        chain
            .http(&HttpRequest {
                host: format!("{}.psibase.io", Wrapper::SERVICE),
                method: "POST".into(),
                target: "/graphql".into(),
                contentType: posted_as.into(),
                body: body.as_bytes().to_vec().into(),
                headers,
            })
            .unwrap()
    }

    /// A TEXT SENT WITH `If-None-Match: *` IS ANSWERED, AND SO IS THE SAME
    /// TEXT SENT NEXT WITHOUT IT: both 200 with the network's name, where
    /// the first is the first text the node is sent for this service.
    ///
    /// Faults it catches: the sender's header handed on when the node
    /// asks the service for its schema (the service then answers that
    /// read "not modified", with no schema in it); an answer to that read
    /// that is no schema kept as "the service publishes none", so that
    /// every later text is refused too.
    #[psibase::test_case(packages("Branding"))]
    fn a_text_sent_with_if_none_match_is_answered_and_so_is_the_next_without_it(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let text = "{ networkName }";
        let with = posted_with(
            &chain,
            "application/graphql",
            text,
            vec![HttpHeader::new("If-None-Match", "*")],
        );
        let next = posted_with(&chain, "application/graphql", text, Vec::new());
        assert_eq!(
            [(with.status, json_of(&with)), (next.status, json_of(&next))],
            [
                (200, the_name_where_none_was_set()),
                (200, the_name_where_none_was_set())
            ],
            "the text sent with `If-None-Match: *`, then the same text without it"
        );
        Ok(())
    }

    /// THE FIRST TEXT SENT TO THIS SERVICE IS ANSWERED: 200 with the
    /// network's name, with nothing added to the request. (Beside the
    /// test above: what the same text is answered when no header came
    /// with it.)
    ///
    /// Faults it catches: the node finding no schema where the service
    /// publishes one; the first text refused while the schema is read.
    #[psibase::test_case(packages("Branding"))]
    fn the_first_text_sent_to_the_queries_is_answered(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let first = posted_with(&chain, "application/graphql", "{ networkName }", Vec::new());
        assert_eq!(
            (first.status, json_of(&first)),
            (200, the_name_where_none_was_set()),
            "the first text this chain's node is sent for the service"
        );
        Ok(())
    }

    /// A JSON BODY WHOSE CONTENT TYPE NAMES A CHARSET IS ANSWERED AS A
    /// QUERY: `{"query": ..}` posted as `application/json; charset=utf-8`
    /// is answered 200 with the network's name, as it is when posted as
    /// `application/json`.
    ///
    /// Faults it catches: a content type compared with its parameters,
    /// so that the body is taken for no query and the request is handed
    /// to the service, which reads no text ("not found").
    #[psibase::test_case(packages("Branding"))]
    fn a_json_body_whose_type_names_a_charset_is_answered_as_a_query(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let body = serde_json::json!({ "query": "{ networkName }" }).to_string();
        let reply = posted_with(&chain, "application/json; charset=utf-8", &body, Vec::new());
        assert_eq!(
            (reply.status, json_of(&reply)),
            (200, the_name_where_none_was_set()),
            "a JSON body posted as `application/json; charset=utf-8`"
        );
        Ok(())
    }

    /// A guest for tests: somebody signed in with a key and no account.
    /// The token of the session the node gives for a proof of the key
    /// (`POST /guest-login` of `transact`: the key, a time within two
    /// minutes, and the key's signature of the node's words for a sign-in
    /// at that time).
    fn guest_token(chain: &psibase::Chain) -> String {
        use k256::ecdsa::signature::Signer;
        let key = k256::ecdsa::SigningKey::from_slice(&[0x5a; 32]).unwrap();
        // The public key as a DER SubjectPublicKeyInfo: an EC key on
        // secp256k1, its point uncompressed.
        let point = key.verifying_key().to_encoded_point(false);
        let spki = [
            &[
                0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
                0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00,
            ][..],
            point.as_bytes(),
        ]
        .concat();
        let exp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 60;
        // (The tester's requests are for hosts under psibase.io.)
        let proof: k256::ecdsa::Signature =
            key.sign(format!("psibase guest login\npsibase.io\n{exp}").as_bytes());
        let reply = chain
            .post(
                account!("transact"),
                "/guest-login",
                HttpBody::json(
                    &serde_json::json!({
                        "key": hex(&spki), "exp": exp, "sig": hex(&proof.to_bytes()),
                    })
                    .to_string(),
                ),
            )
            .unwrap();
        assert_eq!(
            reply.status,
            200,
            "the guest's sign-in: {}",
            String::from_utf8_lossy(&reply.body)
        );
        let said: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        said["access_token"]
            .as_str()
            .expect("the guest's token")
            .to_string()
    }

    /// From here on this chain's node makes visitors sign in, as a node
    /// people reach does (x-http's identity gate; a chain in the tester
    /// has it off until it is set).
    fn visitors_must_sign_in(chain: &psibase::Chain) {
        // Only a test node's own connection may say so: its vault is
        // unlocked as a test node's is.
        chain.unlock_vault();
        let reply = chain
            .http(&HttpRequest {
                host: "x-http.psibase.io".into(),
                method: "PUT".into(),
                target: "/identity_gate".into(),
                contentType: "application/json".into(),
                body: br#"{"required":true}"#.to_vec().into(),
                headers: Vec::new(),
            })
            .unwrap();
        assert_eq!(
            reply.status,
            200,
            "the gate was not set: {}",
            String::from_utf8_lossy(&reply.body)
        );
    }

    /// A GUEST'S SESSION IS TOLD TO STAND BY THE STATUS OF A QUESTION TO
    /// THIS SERVICE. The sign-in page posts `{ __typename }` to
    /// `/graphql` here with a guest's token and reads nothing but the
    /// status: 401 means the session is over. On a node that makes
    /// visitors sign in, the status is the file's: one for a guest's
    /// token, another for no token. (And the gate is what tells them
    /// apart: the same guest is refused a path of this host that a
    /// sign-in does not need.)
    ///
    /// AND A GUEST IS ANSWERED A TEXT THAT ASKS FOR DATA. The supervisor
    /// of somebody who has chosen no account yet posts
    /// `query { networkName }` with the guest's token as it starts. The
    /// node answers that one by asking this service's `/pql` itself,
    /// behind the gate; `{ __typename }` it answers from the schema and
    /// asks the service nothing. So for a case with a `request` the whole
    /// answer to the guest is held, not the status alone: it is the
    /// case's `unset.json` (nothing is set on this chain).
    ///
    /// Faults it catches: the question answered 401 to a guest (every
    /// guest would be signed out by the page); the question answered 200
    /// to nobody (a session that is over would be taken to stand); a
    /// guest's text for data refused, or answered an error or another
    /// value (a guest's supervisor would not start).
    #[psibase::test_case(packages("Branding"))]
    fn a_guests_session_is_told_to_stand_by_the_status_of_a_question(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let held = held();
        let gated: Vec<&HeldCase> = held.cases.iter().filter(|c| c.gated.is_some()).collect();
        assert!(!gated.is_empty(), "{HELD_QUERIES} has no case with `gated`");
        visitors_must_sign_in(&chain);
        let guest = guest_token(&chain);
        assert!(
            gated.iter().any(|case| case.request.is_some()),
            "{HELD_QUERIES} has no case with `gated` that asks the service for data"
        );
        for case in gated {
            let expected = case.gated.as_ref().unwrap();
            let to_guest = posted(&chain, case, &guest);
            assert_eq!(
                (to_guest.status, posted(&chain, case, "").status),
                (expected.guest, expected.nobody),
                "{}: the status to a guest's token, and to no token",
                case.query
            );
            if case.request.is_some() {
                assert_eq!(
                    json_of(&to_guest),
                    case.unset.json,
                    "{}: what a guest is answered, and the file's `unset.json`",
                    case.query
                );
            }
        }
        // The gate is on, and refuses this guest what a sign-in does not need.
        let other = chain.post_auth(
            Wrapper::SERVICE,
            "/not-for-a-guest",
            HttpBody::graphql("{ __typename }"),
            &guest,
        )?;
        assert_eq!(other.status, 401, "a path a guest is refused");
        Ok(())
    }

    /// A GUEST IS ANSWERED THE SCHEMA AND A PREPARED QUERY of this service
    /// on a node that makes visitors sign in. Somebody who has not chosen
    /// an account yet is shown the network's name, and the host in the
    /// browser asks it as a prepared query (`{ networkName }`): the schema
    /// first, then the request. Nobody (no session at all) is refused
    /// both, as at every other address.
    ///
    /// Faults it catches: `/pql-schema` or `/pql` of this service refused
    /// to a guest (no name before a sign-in); either answered to nobody.
    #[psibase::test_case(packages("Branding"))]
    fn a_guest_is_answered_the_schema_and_a_prepared_query(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let held = held();
        let case = held
            .cases
            .iter()
            .find(|c| c.query == "{ networkName }" && c.posted_as == "application/graphql")
            .expect("the case of the host's own question");
        let request = unhex(&case.request.as_ref().expect("its request").concat());
        let answer = case.unset.answer.as_ref().expect("its answer").concat();
        let file = std::fs::read(HELD_SCHEMA).unwrap_or_else(|e| panic!("{HELD_SCHEMA}: {e}"));
        visitors_must_sign_in(&chain);
        let guest = guest_token(&chain);

        let schema = schema_door(&chain, &guest);
        assert_eq!(schema.status, 200, "the schema, to a guest");
        assert!(
            schema.body == file,
            "a guest is answered the schema of the file"
        );
        // The host that asks is a page of another origin (the supervisor's).
        assert_eq!(
            allowed_origins(&schema),
            ["*"],
            "the schema, to a guest's page"
        );
        let reply = pql_door(&chain, &request, AS_THE_BROWSER_HOST, &guest);
        assert_eq!(
            (reply.status, hex(&reply.body)),
            (200, answer),
            "the prepared query, to a guest"
        );
        assert_eq!(
            allowed_origins(&reply),
            ["*"],
            "the answer, to a guest's page"
        );

        assert_eq!(schema_door(&chain, "").status, 401, "the schema, to nobody");
        assert_eq!(
            pql_door(&chain, &request, AS_THE_BROWSER_HOST, "").status,
            401,
            "the prepared query, to nobody"
        );
        Ok(())
    }
}
