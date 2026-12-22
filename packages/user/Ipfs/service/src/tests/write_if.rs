//! On a simulated chain: THE WRITE THAT IS REFUSED WHEN THE FILE CHANGED
//! SINCE IT WAS READ (gofractally/psibase#3098): `setAppPathIf` for an
//! app's folder, `setPathIf` for an account's own paths. The writer says
//! what it read (`was`: an id, or none); the path is set only if that is
//! what is there now; a refusal has the fixed words
//! `core::CHANGED_SINCE_READ`, the words of no other failure, and leaves
//! everything as it was.

use super::*;

const SHOP: AccountNumber = account!("shop");
const OTHER: AccountNumber = account!("other");

/// The action was refused in the fixed words, and in nothing but them.
fn changed(result: ChainEmptyResult) -> bool {
    let said = refused(result);
    assert!(
        !said.contains("grant") && !said.contains("quota") && !said.contains("not stored"),
        "{said}"
    );
    said.contains(core::CHANGED_SINCE_READ)
}

fn id_at(chain: &Chain, who: AccountNumber, path: &str) -> Option<Cid> {
    entry_at(chain, who, path).map(|entry| entry.cid)
}

#[psibase::test_case(packages("Ipfs"))]
fn an_apps_file_is_replaced_only_where_it_is_what_the_writer_read(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    a.grant(SHOP, 4000).get()?;
    let first = store(&chain, alice, b"settings, as first written");
    let second = store(&chain, alice, b"settings, as one device changed them");
    let third = store(&chain, alice, b"settings, as another device changed them");
    let file = "/apps/shop/settings.dat";

    // NONE CREATES: nothing is there, the writer said so, and the folders above are made.
    assert!(entry_at(&chain, alice, "/apps").is_none());
    a.setAppPathIf(SHOP, "settings.dat".into(), first.to_string(), None)
        .get()?;
    assert_eq!(id_at(&chain, alice, file), Some(first));

    // NONE OVER A FILE THAT IS THERE: refused, and the file is as it was.
    let top = root_of(&chain, alice);
    assert!(changed(a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        second.to_string(),
        None
    )));
    assert_eq!(id_at(&chain, alice, file), Some(first));
    assert_eq!(root_of(&chain, alice), top, "nothing of her files changed");

    // A MATCHING `was` REPLACES.
    a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        second.to_string(),
        Some(first.to_string()),
    )
    .get()?;
    assert_eq!(id_at(&chain, alice, file), Some(second));

    // A STALE `was` (two devices read `first`; the other wrote already): refused, and the file is the other's.
    let top = root_of(&chain, alice);
    assert!(changed(a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        third.to_string(),
        Some(first.to_string())
    )));
    assert_eq!(id_at(&chain, alice, file), Some(second));
    assert_eq!(root_of(&chain, alice), top, "nothing of her files changed");
    // It reads again, and its write is taken.
    a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        third.to_string(),
        Some(second.to_string()),
    )
    .get()?;
    assert_eq!(id_at(&chain, alice, file), Some(third));

    // AN ID WHERE NOTHING IS: refused, and NO FOLDER MADE ON THE WAY STAYS.
    // (What a path no longer names is released: the bytes are stored again, as a writer stores what it writes.)
    assert_eq!(store(&chain, alice, b"settings, as first written"), first);
    let top = root_of(&chain, alice);
    assert!(changed(a.setAppPathIf(
        SHOP,
        "drafts/deep/one".into(),
        first.to_string(),
        Some(first.to_string())
    )));
    assert!(entry_at(&chain, alice, "/apps/shop/drafts").is_none());
    assert_eq!(root_of(&chain, alice), top);
    // None there creates, folders and all.
    a.setAppPathIf(SHOP, "drafts/deep/one".into(), first.to_string(), None)
        .get()?;
    assert_eq!(
        id_at(&chain, alice, "/apps/shop/drafts/deep/one"),
        Some(first)
    );

    // The same bytes over themselves, said rightly: taken, and nothing changes.
    let top = root_of(&chain, alice);
    a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        third.to_string(),
        Some(third.to_string()),
    )
    .get()?;
    assert_eq!(root_of(&chain, alice), top);

    // THE UNCONDITIONAL WRITE is as it was: it replaces whatever is there.
    let first = store(
        &chain,
        alice,
        b"settings, replaced with no word of what was read",
    );
    a.setAppPath(SHOP, "settings.dat".into(), first.to_string())
        .get()?;
    assert_eq!(id_at(&chain, alice, file), Some(first));

    // WHAT IS REFUSED TODAY IS REFUSED IN TODAY'S WORDS, whatever `was` says, and is not this refusal.
    // An app with no grant (another app's folder is not reached by naming it).
    for was in [None, Some(first.to_string())] {
        let said = refused(a.setAppPathIf(
            OTHER,
            "settings.dat".into(),
            second.to_string(),
            was.clone(),
        ));
        assert!(said.contains("has no grant"), "{said}");
        assert!(!said.contains(core::CHANGED_SINCE_READ), "{said}");
        // A path that would leave the app's folder.
        let said = refused(a.setAppPathIf(
            SHOP,
            "../other/settings.dat".into(),
            second.to_string(),
            was.clone(),
        ));
        assert!(!said.contains(core::CHANGED_SINCE_READ), "{said}");
        // Another account: the grant is alice's, the files written are the sender's own.
        let b = Wrapper::push_from(&chain, bob);
        let said =
            refused(b.setAppPathIf(SHOP, "settings.dat".into(), second.to_string(), was.clone()));
        assert!(said.contains("has no grant"), "{said}");
    }
    assert!(entry_at(&chain, alice, "/apps/other").is_none());
    assert!(root_of(&chain, bob).is_none());
    assert_eq!(id_at(&chain, alice, file), Some(first));
    // Over the quota, with the right `was`: the quota's words.
    let large = store(&chain, alice, &[7u8; 5000]);
    let said = refused(a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        large.to_string(),
        Some(first.to_string()),
    ));
    assert!(said.contains("over the quota"), "{said}");
    assert_eq!(id_at(&chain, alice, file), Some(first));
    // A `was` that is no content id; and this form takes nothing out.
    let said = refused(a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        second.to_string(),
        Some("not an id".into()),
    ));
    assert!(said.contains("was is not a content id"), "{said}");
    let said = refused(a.setAppPathIf(
        SHOP,
        "settings.dat".into(),
        String::new(),
        Some(first.to_string()),
    ));
    assert!(said.contains("takes nothing out"), "{said}");
    assert_eq!(id_at(&chain, alice, file), Some(first));

    every_count_is_exact(&chain, "after conditional writes, taken and refused");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn an_accounts_own_path_is_set_only_where_it_is_what_the_writer_read(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let first = store(&chain, alice, b"notes");
    let second = store(&chain, alice, b"notes, changed");
    a.mkdir("/docs".into()).get()?;

    // None creates; none over what is there is refused.
    a.setPathIf("/docs/notes.txt".into(), first.to_string(), None)
        .get()?;
    assert_eq!(id_at(&chain, alice, "/docs/notes.txt"), Some(first));
    assert!(changed(a.setPathIf(
        "/docs/notes.txt".into(),
        second.to_string(),
        None
    )));
    // A stale id is refused and the file is as it was; the right one replaces.
    let top = root_of(&chain, alice);
    assert!(changed(a.setPathIf(
        "/docs/notes.txt".into(),
        second.to_string(),
        Some(second.to_string())
    )));
    assert_eq!(id_at(&chain, alice, "/docs/notes.txt"), Some(first));
    assert_eq!(root_of(&chain, alice), top);
    a.setPathIf(
        "/docs/notes.txt".into(),
        second.to_string(),
        Some(first.to_string()),
    )
    .get()?;
    assert_eq!(id_at(&chain, alice, "/docs/notes.txt"), Some(second));

    // A file stored compressed is the entry of the name before `.br`: that entry is what is compared.
    let packed = store(&chain, alice, b"stands for a Brotli stream");
    assert!(changed(a.setPathIf(
        "/docs/notes.txt.br".into(),
        packed.to_string(),
        None
    )));
    a.setPathIf(
        "/docs/notes.txt.br".into(),
        packed.to_string(),
        Some(second.to_string()),
    )
    .get()?;
    assert_eq!(id_at(&chain, alice, "/docs/notes.txt"), Some(packed));

    // The whole files (`/`): compared with the account's top folder.
    let empty = put_folder(&chain, alice, &[]);
    let top = root_of(&chain, alice).unwrap();
    assert!(changed(a.setPathIf("/".into(), empty.to_string(), None)));
    assert!(changed(a.setPathIf(
        "/".into(),
        empty.to_string(),
        Some(empty.to_string())
    )));
    assert_eq!(root_of(&chain, alice), Some(top));
    a.setPathIf("/".into(), empty.to_string(), Some(top.to_string()))
        .get()?;
    assert_eq!(root_of(&chain, alice), Some(empty));
    // Somebody with no files yet: none is what is there.
    let b = Wrapper::push_from(&chain, bob);
    let bobs = put_folder(&chain, bob, &[]);
    assert!(changed(b.setPathIf(
        "/".into(),
        bobs.to_string(),
        Some(bobs.to_string())
    )));
    assert!(root_of(&chain, bob).is_none());
    b.setPathIf("/".into(), bobs.to_string(), None).get()?;
    assert_eq!(root_of(&chain, bob), Some(bobs));
    // There is no way to name another account's files: what bob sets is bob's.
    assert_eq!(root_of(&chain, alice), Some(empty));

    every_count_is_exact(&chain, "after conditional writes of an account's own paths");
    Ok(())
}

/// One `setAppPathIf` sent with `hex` as its packed arguments: the error
/// it ended with ("" for none). (`nth`: each sending is a transaction of
/// its own, though its action is the same bytes as another's.)
fn raw(chain: &Chain, sender: AccountNumber, hex: &str, nth: u32) -> String {
    let data: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let mut transaction = Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender,
            service: IPFS,
            method: MethodNumber::from("setAppPathIf"),
            rawData: data.into(),
        }],
        claims: vec![],
    };
    chain.fill_tapos(&mut transaction, 2 + nth);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    trace
        .error
        .map(|error| error.to_string())
        .unwrap_or_default()
}

/// THE BYTES THE CLIENT PLUGIN PACKS for `setAppPathIf` (a tuple, with
/// `was` an id and with none; kept as the vectors file the plugin's own
/// test writes and compares, and the client's host reads) ARE READ BY THE
/// SERVICE AS THOSE ARGUMENTS: with none the write creates and is refused
/// over a file; with the id it replaces exactly the file of that id.
#[psibase::test_case(packages("Ipfs"))]
fn the_bytes_the_client_plugin_packs_are_read_as_what_the_writer_read(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../Supervisor/ui/src/host/set-app-path-if.vectors.json"
    ))?;
    let (some, none) = (
        vectors["some"]["hex"].as_str().unwrap(),
        vectors["none"]["hex"].as_str().unwrap(),
    );
    let (alice, _) = people(&chain);
    let a = Wrapper::push_from(&chain, alice);
    assert_eq!(vectors["app"], "shop");
    a.grant(SHOP, 4000).get()?;
    let id = store(&chain, alice, b"the file as it is written");
    let was = store(&chain, alice, b"the file as it was read");
    assert_eq!(vectors["id"], id.to_string());
    assert_eq!(vectors["some"]["was"], was.to_string());
    assert!(vectors["none"]["was"].is_null());
    let file = format!("/apps/shop/{}", vectors["path"].as_str().unwrap());

    // `was` an id, where nothing is: refused in the fixed words.
    let said = raw(&chain, alice, some, 0);
    assert!(said.contains(core::CHANGED_SINCE_READ), "{said}");
    // None: creates.
    assert_eq!(raw(&chain, alice, none, 1), "");
    assert_eq!(id_at(&chain, alice, &file), Some(id));
    // None over the file: refused. The id that was read, where another file is: refused.
    let said = raw(&chain, alice, none, 2);
    assert!(said.contains(core::CHANGED_SINCE_READ), "{said}");
    let said = raw(&chain, alice, some, 3);
    assert!(said.contains(core::CHANGED_SINCE_READ), "{said}");
    // The file the vector says was read is there: replaced.
    a.setAppPath(
        SHOP,
        vectors["path"].as_str().unwrap().into(),
        was.to_string(),
    )
    .get()?;
    let id = store(&chain, alice, b"the file as it is written");
    assert_eq!(raw(&chain, alice, some, 4), "");
    assert_eq!(id_at(&chain, alice, &file), Some(id));
    Ok(())
}
