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

    // ---- the network's logo (gofractally/psibase#2524) ----
    //
    // The logo is ONE FILE OF THIS ACCOUNT'S OWN FILES in the file store
    // (`/network_logo`), written by this service's own action for the
    // `branding` account and by nobody else. This service answers
    // `/network_logo`, the address every page uses (through its own host:
    // `/proxy/branding/network_logo`), by reading that file, and only where
    // its bytes are a PNG, JPEG or WebP image of at most 32 KiB. Nothing of
    // it is in `sites`.

    const HOST: &str = "branding.psibase.io";
    /// A PNG by its first bytes (nothing here or in the service decodes one).
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR and the rest";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF and the rest";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 and the rest";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0 and the rest";
    const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
    const HTML: &[u8] = b"<!doctype html><html><body><script>document.title='ran'</script></body></html>";

    fn header(reply: &HttpReply, name: &str) -> String {
        reply.headers.iter().find(|h| h.matches(name)).map(|h| h.value.to_string_lossy().to_string()).unwrap_or_default()
    }

    fn asked(chain: &psibase::Chain, method: &str, target: &str, headers: Vec<HttpHeader>) -> HttpReply {
        chain.http(&HttpRequest { host: HOST.into(), method: method.into(), target: target.into(), contentType: "".into(), body: Vec::new().into(), headers }).unwrap()
    }

    fn logo_of(chain: &psibase::Chain) -> HttpReply {
        asked(chain, "GET", "/network_logo", vec![])
    }

    /// What the query says of the logo: its path (`logo`) and its content id (`logoId`).
    fn says(chain: &psibase::Chain) -> (serde_json::Value, serde_json::Value) {
        let reply: serde_json::Value = chain.graphql(Wrapper::SERVICE, "{ logo logoId }").unwrap();
        (reply["data"]["logo"].clone(), reply["data"]["logoId"].clone())
    }

    fn next_block(chain: &psibase::Chain) {
        chain.finish_block();
        chain.start_block();
    }

    /// Why `setLogo(bytes)` by `who` was refused; "": it was not.
    fn set_logo(chain: &psibase::Chain, who: AccountNumber, bytes: &[u8]) -> String {
        let refused = Wrapper::push_from(chain, who).setLogo(bytes.to_vec()).get().err().map(|e| e.to_string()).unwrap_or_default();
        next_block(chain);
        refused
    }

    /// The bytes stored as one chunk by the `branding` account itself, and
    /// their content id: what the account can do in the file store with no
    /// help from this service.
    fn stored_by_hand(chain: &psibase::Chain, bytes: &[u8]) -> String {
        let hash = ipfs_core::sha256(bytes);
        ipfs::Wrapper::push_from(chain, Wrapper::SERVICE).putChunks(vec![ipfs::ChunkIn { hash, data: bytes.to_vec() }], ipfs_core::OBJECTIVE).get().unwrap();
        ipfs_core::Cid::raw(hash).to_string()
    }

    /// WHO MAY SET THE NAME AND THE LOGO: the account `branding`, and no
    /// other. (Unchanged: it is what the service has always asked.)
    #[psibase::test_case(packages("Branding"))]
    fn only_the_branding_account_sets_the_name_and_the_logo(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        let alice = account!("alice");
        let only = "Only the 'branding' account is authorized to set network branding";
        assert!(Wrapper::push_from(&chain, alice).setNetworkName("renamed1".to_string()).get().unwrap_err().to_string().contains(only));
        assert!(set_logo(&chain, alice, PNG).contains(only));
        assert!(Wrapper::push_from(&chain, alice).removeLogo().get().unwrap_err().to_string().contains(only));
        assert_eq!(says(&chain), (serde_json::json!(""), serde_json::Value::Null));
        // The account itself: with a logo set, another account still cannot take it out.
        assert_eq!(set_logo(&chain, Wrapper::SERVICE, PNG), "");
        assert!(Wrapper::push_from(&chain, alice).removeLogo().get().unwrap_err().to_string().contains(only));
        next_block(&chain);
        assert_eq!(says(&chain).0, "/network_logo");
        let name: serde_json::Value = chain.graphql(Wrapper::SERVICE, "{ networkName }").unwrap();
        assert_eq!(name["data"]["networkName"], "psibase");
        Ok(())
    }

    /// WHETHER THE NETWORK HAS A LOGO IS ANSWERED AS DATA: a page asks
    /// `logo` before it asks for the logo's file, which answers "not
    /// found" on a network without one (an error in every page's console
    /// on every load, seen 2026-12-10). Empty: none; otherwise its path
    /// on this service's host. THE LOGO IS A FILE OF THIS ACCOUNT'S FILES
    /// in the file store, served here as an image and as nothing else.
    #[psibase::test_case(packages("Branding"))]
    fn the_logo_is_a_file_of_this_accounts_own_files(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use psibase::services::sites::Wrapper as Sites;
        assert_eq!(says(&chain), (serde_json::json!(""), serde_json::Value::Null));
        assert_eq!(logo_of(&chain).status, 404);

        assert_eq!(set_logo(&chain, Wrapper::SERVICE, PNG), "");
        let id = ipfs_core::Cid::raw(ipfs_core::sha256(PNG)).to_string();
        assert_eq!(says(&chain), (serde_json::json!("/network_logo"), serde_json::json!(id)));

        // Served at the one address pages use, as an image and as nothing
        // else: the reply is made here, whole.
        let reply = logo_of(&chain);
        assert_eq!((reply.status, reply.contentType.as_str(), &reply.body[..]), (200, "image/png", PNG));
        assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff");
        assert_eq!(header(&reply, "Content-Security-Policy"), "sandbox; default-src 'none'");
        assert_eq!(header(&reply, "Cache-Control"), "no-cache");
        let tag = header(&reply, "ETag");
        assert_eq!(tag, format!("\"{id}\""));
        for never in ["Set-Cookie", "Location", "Access-Control-Allow-Origin", "Content-Encoding", "Content-Disposition"] {
            assert!(!reply.headers.iter().any(|h| h.matches(never)), "{never} is sent with the logo");
        }
        // As pages ask for it, with the id as a version; a browser that has it is told so; HEAD has no bytes.
        assert_eq!(asked(&chain, "GET", &format!("/network_logo?v={id}"), vec![]).status, 200);
        let kept = asked(&chain, "GET", "/network_logo", vec![HttpHeader::new("If-None-Match", &tag)]);
        assert_eq!((kept.status, kept.body.len()), (304, 0));
        let head = asked(&chain, "HEAD", "/network_logo", vec![]);
        assert_eq!((head.status, head.contentType.as_str(), head.body.len()), (200, "image/png", 0));
        assert_eq!(asked(&chain, "POST", "/network_logo", vec![]).status, 404);

        // It is a file of this account's files in the file store, and nothing of it is in `sites`.
        let at = chain.http(&HttpRequest { host: "ipfs.psibase.io".into(), method: "GET".into(), target: "/@branding/network_logo".into(), contentType: "".into(), body: Vec::new().into(), headers: vec![] }).unwrap();
        assert_eq!((at.status, &at.body[..]), (200, PNG));
        assert!(Sites::push(&chain).getProps(Wrapper::SERVICE, "/network_logo".to_string().into()).get().ok().flatten().is_none(), "sites holds a row for the logo");

        // Another image in its place: served as what its bytes say, under its own id.
        assert_eq!(set_logo(&chain, Wrapper::SERVICE, JPEG), "");
        let reply = logo_of(&chain);
        assert_eq!((reply.status, reply.contentType.as_str(), &reply.body[..]), (200, "image/jpeg", JPEG));
        assert_ne!(header(&reply, "ETag"), tag);
        assert_eq!(asked(&chain, "GET", "/network_logo", vec![HttpHeader::new("If-None-Match", &tag)]).status, 200);
        assert_eq!(set_logo(&chain, Wrapper::SERVICE, WEBP), "");
        assert_eq!(logo_of(&chain).contentType, "image/webp");

        // Removed: none, as data and at the address. Removed again: the file store says nothing is there.
        Wrapper::push_from(&chain, Wrapper::SERVICE).removeLogo().get()?;
        next_block(&chain);
        assert_eq!(says(&chain), (serde_json::json!(""), serde_json::Value::Null));
        assert_eq!(logo_of(&chain).status, 404);
        assert!(Wrapper::push_from(&chain, Wrapper::SERVICE).removeLogo().get().unwrap_err().to_string().contains("nothing is at that path"));
        Ok(())
    }

    /// ONLY AN IMAGE IS STORED OR SERVED AS THE LOGO. The logo is shown on
    /// every page of every app, the trusted ones among them, and through
    /// each app's own host: what is not a PNG, JPEG or WebP image by its
    /// first bytes (an SVG, a page, a GIF, text), or is larger than 32 KiB,
    /// is refused by `setLogo` in plain words; and where the `branding`
    /// account puts such a thing at the logo's path by hand, in the file
    /// store, the address says "not found" and the query says there is no
    /// logo.
    #[psibase::test_case(packages("Branding"))]
    fn only_an_image_is_stored_or_served_as_the_logo(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let branding = Wrapper::SERVICE;
        let large = [PNG, &vec![0u8; crate::MAX_LOGO][..]].concat();
        for (what, bytes) in [("an SVG", SVG), ("a page", HTML), ("a GIF", GIF), ("text", &b"hello"[..]), ("four bytes of a PNG", &b"\x89PNG"[..])] {
            assert!(set_logo(&chain, branding, bytes).contains("a network's logo is a PNG, JPEG or WebP image"), "{what}");
        }
        assert!(set_logo(&chain, branding, &large).contains("a network's logo is at most 32 KiB"));
        assert!(set_logo(&chain, branding, b"").contains("a network's logo is a PNG, JPEG or WebP image"));
        assert_eq!((says(&chain).0, logo_of(&chain).status), (serde_json::json!(""), 404));

        // By hand, at the logo's path: each is "no logo".
        let no_logo = |chain: &psibase::Chain, what: &str| {
            let reply = logo_of(chain);
            assert_eq!(reply.status, 404, "{what} is served as the logo");
            assert!(!reply.contentType.starts_with("image/") && !reply.contentType.contains("html"), "{what}: {}", reply.contentType);
            assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff", "{what}");
            assert_eq!(says(chain), (serde_json::json!(""), serde_json::Value::Null), "{what}");
        };
        for (what, bytes) in [("a page", HTML), ("an SVG", SVG), ("a GIF", GIF), ("an image of more than 32 KiB", &large[..])] {
            let id = stored_by_hand(&chain, bytes);
            ipfs::Wrapper::push_from(&chain, branding).setPath("/network_logo".into(), id).get()?;
            next_block(&chain);
            no_logo(&chain, what);
        }
        // An image the account says is stored compressed (`network_logo.br`: the entry `network_logo`).
        let id = stored_by_hand(&chain, PNG);
        ipfs::Wrapper::push_from(&chain, branding).setPath("/network_logo.br".into(), id).get()?;
        next_block(&chain);
        no_logo(&chain, "a file stored compressed");
        // A folder of that name, with a page in it.
        ipfs::Wrapper::push_from(&chain, branding).unpin("/network_logo".into()).get()?;
        ipfs::Wrapper::push_from(&chain, branding).mkdir("/network_logo".into()).get()?;
        let page = stored_by_hand(&chain, HTML);
        ipfs::Wrapper::push_from(&chain, branding).setPath("/network_logo/index.html".into(), page).get()?;
        next_block(&chain);
        no_logo(&chain, "a folder");
        for target in ["/network_logo/", "/network_logo/index.html"] {
            let reply = asked(&chain, "GET", target, vec![]);
            assert!(reply.status != 200 || !reply.contentType.contains("html") || !String::from_utf8_lossy(&reply.body).contains("document.title"), "{target} answers with the page");
        }
        // The action puts an image where the folder was.
        assert_eq!(set_logo(&chain, branding, PNG), "");
        assert_eq!((logo_of(&chain).status, logo_of(&chain).contentType.as_str()), (200, "image/png"));
        Ok(())
    }

    /// NOTHING OF THIS PACKAGE IS IN `sites`: the plugin (`/plugin.wasm`,
    /// the package's one site file) is in the folder `site` of this
    /// account's files in the file store, and is served from there.
    #[psibase::test_case(packages("Branding"))]
    fn the_plugin_is_served_from_the_file_store(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use psibase::services::sites::Wrapper as Sites;
        for path in ["/plugin.wasm", "/network_logo", "/index.html"] {
            assert!(Sites::push(&chain).getProps(Wrapper::SERVICE, path.to_string().into()).get().ok().flatten().is_none(), "sites holds {path} for branding");
        }
        // (The package's site is stored compressed where that saves: asked for as a browser asks.)
        let reply = asked(&chain, "GET", "/plugin.wasm", vec![HttpHeader::new("Accept-Encoding", "br")]);
        assert_eq!((reply.status, reply.contentType.as_str()), (200, "application/wasm"));
        assert!(header(&reply, "Content-Encoding") == "br" || reply.body.starts_with(b"\0asm"));
        let at = chain.http(&HttpRequest { host: "ipfs.psibase.io".into(), method: "GET".into(), target: "/@branding/site/plugin.wasm".into(), contentType: "".into(), body: Vec::new().into(), headers: vec![HttpHeader::new("Accept-Encoding", "br")] }).unwrap();
        assert_eq!(at.status, 200);
        Ok(())
    }

    /// The plugin asks nothing of `sites`: it adds this service's own
    /// actions and no other service's.
    #[test]
    fn the_plugin_imports_nothing_of_sites() {
        for (file, text) in [("impl.wit", include_str!("../../plugin/wit/impl.wit")), ("Cargo.toml", include_str!("../../plugin/Cargo.toml")), ("lib.rs", include_str!("../../plugin/src/lib.rs"))] {
            assert!(!text.contains("sites:plugin") && !text.contains("sites::plugin"), "the plugin's {file} names the sites plugin");
        }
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

    // THE NETWORK'S PROFILE IS ONE DOCUMENT, PROVEN BY ITS CONTENT ID. The
    // branding account sets a pjson document of at most 16 KiB; this
    // service stores it in the content store and the name event carries
    // its id (one raw chunk: 01 55 12 20 and the SHA-256 of the
    // document). A change is emitted at once; the same document again
    // emits nothing; from JSON text it is the same document; removing it
    // emits an event with no profile. The logo is stored for convenience
    // and proves nothing by itself.
    #[psibase::test_case(packages("Branding", "Merkle", "Ipfs"))]
    fn the_profiles_id_is_emitted_with_the_name(chain: psibase::Chain) -> Result<(), psibase::Error> {
        chain.new_account(account!("alice"))?;
        let id_of = |bytes: &[u8]| -> Vec<u8> { [&[1u8, 0x55, 0x12, 0x20][..], &psibase::sha256(bytes)[..]].concat() };
        let said = || -> Option<String> {
            let reply: serde_json::Value = chain.graphql(Wrapper::SERVICE, "query { networkProfile }").unwrap();
            reply["data"]["networkProfile"].as_str().map(str::to_string)
        };
        // What the content store serves by an id (its own door: a GET of /ipfs/<id>).
        let served = |id: &str| -> Option<Vec<u8>> {
            let reply = chain.get(account!("ipfs"), &format!("/ipfs/{id}")).ok()?;
            (reply.status == 200).then(|| reply.body.clone())
        };
        Wrapper::push_from(&chain, Wrapper::SERVICE).setNetworkName("renamed1".to_string()).get()?;
        chain.finish_block();
        assert_eq!((name_events(&chain)[0].profile.clone(), said()), (vec![], None), "none is the default");

        let text = r#"{"name":"Renamed One","description":"A network for tests","links":[{"label":"Home","url":"https://example.org"}]}"#;
        let document = psio::pjson_json::from_json(text).unwrap();
        // Refused: another account; bytes that are not pjson; more than 16 KiB; text that is not JSON.
        let set = |who: AccountNumber, document: &[u8]| Wrapper::push_from(&chain, who).setProfile(document.to_vec()).get();
        assert!(set(account!("alice"), &document).unwrap_err().to_string().contains("Only the 'branding' account"));
        assert!(set(Wrapper::SERVICE, b"\xff\xfe not a frame").unwrap_err().to_string().contains("a pjson document"));
        let large = psio::pjson_json::from_json(&format!("{{\"about\":\"{}\"}}", "x".repeat(crate::MAX_PROFILE))).unwrap();
        assert!(set(Wrapper::SERVICE, &large).unwrap_err().to_string().contains("at most 16 KiB"));
        assert!(Wrapper::push_from(&chain, Wrapper::SERVICE).setProfileJson("{not json".to_string()).get().unwrap_err().to_string().contains("not JSON text"));
        assert_eq!(said(), None);

        set(Wrapper::SERVICE, &document)?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[1].serial, events[1].name.as_str(), events[1].profile.clone()), (2, 2, "renamed1", id_of(&document)));
        // The document is in the content store under the id said, as it was given.
        let id = said().expect("the profile's id");
        assert!(id.starts_with("bafkrei") && id.len() == 59, "{id}");
        assert_eq!(served(&id), Some(document.clone()));
        // The same again, as bytes and as the JSON text it was made from: nothing is emitted.
        set(Wrapper::SERVICE, &document)?;
        Wrapper::push_from(&chain, Wrapper::SERVICE).setProfileJson(text.to_string()).get()?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 2);

        // THE LOGO: a PNG, JPEG or WebP image of at most 32 KiB, stored, its
        // id answered; nothing is emitted for it. The document names it.
        let image = [PNG, b" a small picture"].concat();
        let logo = |who: AccountNumber, image: &[u8]| Wrapper::push_from(&chain, who).setLogo(image.to_vec()).get();
        assert!(logo(account!("alice"), &image).unwrap_err().to_string().contains("Only the 'branding' account"));
        assert!(logo(Wrapper::SERVICE, b"<svg/>").unwrap_err().to_string().contains("a PNG, JPEG or WebP image"));
        assert!(logo(Wrapper::SERVICE, &[&image[..], &vec![0u8; crate::MAX_LOGO][..]].concat()).unwrap_err().to_string().contains("at most 32 KiB"));
        let icon = logo(Wrapper::SERVICE, &image)?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 2, "a logo alone proves nothing");
        assert_eq!(served(&icon), Some(image.clone()));
        let with_icon = format!(r#"{{"name":"Renamed One","icon":"{icon}"}}"#);
        Wrapper::push_from(&chain, Wrapper::SERVICE).setProfileJson(with_icon.clone()).get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!((events.len(), events[2].profile.clone()), (3, id_of(&psio::pjson_json::from_json(&with_icon).unwrap())));

        // A later name carries the profile; removing it emits an event with none.
        Wrapper::push_from(&chain, Wrapper::SERVICE).setNetworkName("renamed2".to_string()).get()?;
        chain.finish_block();
        Wrapper::push_from(&chain, Wrapper::SERVICE).removeProfile().get()?;
        chain.finish_block();
        let events = name_events(&chain);
        assert_eq!(events.len(), 5);
        assert_eq!((events[3].name.as_str(), events[3].profile.clone()), ("renamed2", events[2].profile.clone()));
        assert_eq!((events[4].serial, events[4].profile.clone(), said()), (5, vec![], None));
        Wrapper::push_from(&chain, Wrapper::SERVICE).removeProfile().get()?;
        chain.finish_block();
        assert_eq!(name_events(&chain).len(), 5);
        assert!(Wrapper::push_from(&chain, account!("alice")).removeProfile().get().unwrap_err().to_string().contains("Only the 'branding' account"));
        Ok(())
    }
}
