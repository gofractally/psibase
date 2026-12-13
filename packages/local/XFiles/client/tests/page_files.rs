//! THE FILES APP'S PAGE KEEPS FILES AT A HOST THROUGH ITS PLUGIN
//! (`xfiles_client::page_files`, exported by `hosts_interface!(.., files)`):
//! the page hands parts and names, the plugin's own store reaches the host
//! by the platform's way out (`host::outside`, played here: the request
//! goes to the played host). The page contacts no host and signs nothing.
//!
//! Shown: a sealed file of several parts and a small unsealed one, read
//! back part by part and whole by another reader of the same list; the
//! host keeps exactly what the list names after each step, with no request
//! made for what a replacement or a removal left; the person is asked
//! before a file is replaced or removed, and "no" changes nothing; a file
//! too large is refused when it is begun; parts out of order and short
//! parts are refused; a copy by pin sends no bytes; and nobody but the
//! app's own page may call.

mod played;
use played::{serve, CHAIN_HEX, DOMAIN, NODE, NOW};
use psibase_client_plugin::envelope::{Envelope, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psio::pssz::{Pssz, PsszPack, PsszUnpack};
use xfiles_client::api::{HostFile, HostUpload, Put};
use xfiles_client::files;
use xfiles_wire as wire;

mod hosts {
    xfiles_client_api::hosts_interface!("ipfs.hosts");
}
xfiles_client::hosts_handler!(Hosts, hosts::ApiHandler);
psibase_client_plugin::export! {
    interfaces: [hosts::api::Tag],
    tables: [xfiles_client::RootSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move { hosts::api_dispatch(&Hosts, &m.method, &m.body).await },
}
use __dispatcher as plugin;

const VIEW: &str = "ipfs/view";

fn bytes_of(size: usize, seed: u32) -> Vec<u8> {
    (0..size)
        .map(|i| (((i as u32).wrapping_add(seed)).wrapping_mul(2654435761) >> 24) as u8)
        .collect()
}

struct Page {
    next: u64,
}
impl Page {
    fn raw<A: PsszPack<Pssz>>(
        &mut self,
        from: &str,
        origin: &str,
        method: &str,
        args: &A,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body: psio::to_pssz(args),
                ..Envelope::default()
            },
            plugin,
        );
        let reply = serve(request, |request, body| {
            broker::reply(plugin, request, OK, body)
        });
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }
    fn call_from<A: PsszPack<Pssz>, R: PsszPack<Pssz> + PsszUnpack<Pssz>>(
        &mut self,
        from: &str,
        origin: &str,
        method: &str,
        args: &A,
    ) -> Result<R, String> {
        self.raw(from, origin, method, args)
            .map(|body| psio::from_pssz(&body).unwrap())
    }
    fn call<A: PsszPack<Pssz>, R: PsszPack<Pssz> + PsszUnpack<Pssz>>(
        &mut self,
        method: &str,
        args: &A,
    ) -> Result<R, String> {
        self.call_from(VIEW, "ipfs", method, args)
    }
    /// A method that answers nothing.
    fn done<A: PsszPack<Pssz>>(&mut self, method: &str, args: &A) -> Result<(), String> {
        self.raw(VIEW, "ipfs", method, args).map(|_| ())
    }
    /// A file handed over as a page does: begun, its parts in order, ended.
    fn put(&mut self, path: &str, bytes: &[u8], sealed: bool) -> Result<Put, String> {
        let begun: HostUpload = self.call(
            "put_begin",
            &(
                DOMAIN.to_string(),
                path.to_string(),
                bytes.len() as u64,
                sealed,
            ),
        )?;
        assert_eq!(begun.have, 0);
        for (index, part) in bytes.chunks(begun.part_size as usize).enumerate() {
            let stored: bool =
                self.call("put_part", &(begun.upload, index as u32, part.to_vec()))?;
            assert!(stored);
        }
        self.call("put_end", &(begun.upload,))
    }
    fn files(&mut self) -> Vec<HostFile> {
        self.call("files", &(DOMAIN.to_string(),)).unwrap()
    }
    fn read(&mut self, file: &HostFile) -> Vec<u8> {
        let mut out = Vec::new();
        for index in 0..file.parts.len() as u32 {
            let part: Vec<u8> = self
                .call("get_part", &(DOMAIN.to_string(), file.path.clone(), index))
                .unwrap();
            out.extend(part);
        }
        out
    }
}

fn outside() -> u32 {
    played::OUTSIDE.with(|n| *n.borrow())
}
fn asked() -> usize {
    played::ASKED.with(|a| a.borrow().len())
}
/// What the host keeps for the account: (blocks, of them live).
fn kept() -> (usize, usize) {
    NODE.with(|n| {
        let n = n.borrow();
        (
            n.due.len(),
            n.due.values().filter(|due| **due == played::LIVE).count(),
        )
    })
}
/// What the list names: every file's parts, an unsealed file's own block (its one part), and the list's block.
fn named(files: &[HostFile]) -> usize {
    files.iter().map(|f| f.parts.len()).sum::<usize>() + 1
}

#[test]
fn the_page_keeps_files_at_a_host_through_its_plugin() {
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "ipfs");
    NODE.with(|n| n.borrow_mut().quota = 64 << 20);
    broker::login(plugin, "alice", "ipfs", CHAIN_HEX);
    let mut page = Page { next: 100 };

    // ---- NOBODY BUT THE APP'S OWN PAGE: another app's page, the app's plugin code with no page, a page of the
    // app on a chain of calls another app started.
    for (from, origin) in [("chat/view", "chat"), ("ipfs", "ipfs"), (VIEW, "chat")] {
        let no: Result<Vec<HostFile>, String> =
            page.call_from(from, origin, "files", &(DOMAIN.to_string(),));
        assert!(no.is_err_and(|why| why.contains("own page only")));
        let no: Result<HostUpload, String> = page.call_from(
            from,
            origin,
            "put_begin",
            &(DOMAIN.to_string(), "a".to_string(), 10u64, true),
        );
        assert!(no.is_err_and(|why| why.contains("own page only")));
    }
    assert_eq!(outside(), 0, "and nothing left for a host");

    // ---- TOO LARGE IS SAID WHEN THE FILE IS BEGUN, before a byte is sent or a session opened.
    let unit = (files::PART - 16) as u64;
    let no: Result<HostUpload, String> = page.call(
        "put_begin",
        &(
            DOMAIN.to_string(),
            "huge".to_string(),
            unit * (files::MAX_PARTS as u64) + 1,
            true,
        ),
    );
    assert!(
        no.as_ref()
            .is_err_and(|why| why.contains("larger than 2 GB")),
        "{no:?}"
    );
    let no: Result<HostUpload, String> = page.call(
        "put_begin",
        &(
            DOMAIN.to_string(),
            "plain-large".to_string(),
            1_040_001u64,
            false,
        ),
    );
    assert!(no.is_err_and(|why| why.contains("Seal it")));
    assert_eq!(outside(), 0);

    // ---- A SEALED FILE OF THREE PARTS and a small unsealed one.
    let movie = bytes_of(2 * files::CHUNK + 4321, 3);
    let put = page.put("films/one.mp4", &movie, true).unwrap();
    assert_eq!(put.cid, files::file_id(&movie), "the id of the plain bytes");
    assert_eq!(put.parts, 3);
    let note = bytes_of(70_000, 4);
    let put = page.put("notes/a.txt", &note, false).unwrap();
    assert_eq!((put.cid, put.parts), (files::file_id(&note), 1));
    assert!(
        outside() > 0,
        "every request left by the platform's way out"
    );
    assert_eq!(asked(), 0, "nothing was asked of the person for new files");
    let list = page.files();
    assert_eq!(
        list.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["films/one.mp4", "notes/a.txt"]
    );
    assert!(!list[0].sealed_key.is_empty() && list[1].sealed_key.is_empty());
    assert_eq!(page.read(&list[0]), movie);
    assert_eq!(page.read(&list[1]), note);
    // The host cannot read the sealed one: no block of it is the plain bytes' chunk.
    NODE.with(|n| {
        let n = n.borrow();
        for part in &list[0].parts {
            let block = &n.blocks[&wire::cid_text(part)];
            assert!(!movie
                .windows(64)
                .step_by(files::CHUNK / 4)
                .any(|w| block.windows(64).any(|b| b == w)));
        }
    });
    // (The list blocks of the first update are superseded by the second and released by it.)
    let (blocks, live) = kept();
    assert_eq!(
        live,
        named(&list),
        "the host keeps live what the list names"
    );
    assert_eq!(blocks, live, "and nothing else");

    // ---- PARTS IN ORDER, OF THE SIZE SAID; an upload not ended names nothing.
    let other = bytes_of(1_500_000, 9);
    let begun: HostUpload = page
        .call(
            "put_begin",
            &(
                DOMAIN.to_string(),
                "films/two.mp4".to_string(),
                other.len() as u64,
                true,
            ),
        )
        .unwrap();
    assert_eq!(begun.part_size as u64, unit);
    let second = other[unit as usize..].to_vec();
    let no: Result<bool, String> = page.call("put_part", &(begun.upload, 1u32, second.clone()));
    assert!(no.is_err_and(|why| why.contains("in order")));
    let no: Result<bool, String> =
        page.call("put_part", &(begun.upload, 0u32, other[..1000].to_vec()));
    assert!(no.is_err_and(|why| why.contains("bytes")));
    let no: Result<Put, String> = page.call("put_end", &(begun.upload,));
    assert!(no.is_err_and(|why| why.contains("0 of 1500000")));
    let ok: bool = page
        .call(
            "put_part",
            &(begun.upload, 0u32, other[..unit as usize].to_vec()),
        )
        .unwrap();
    assert!(ok);
    // The page goes away here (or aborts): the part is stored and never named.
    page.done("put_abort", &(begun.upload,)).unwrap();
    let no: Result<bool, String> = page.call("put_part", &(begun.upload, 1u32, second));
    assert!(no.is_err_and(|why| why.contains("no such upload")));
    assert_eq!(page.files().len(), 2);
    let (blocks, live) = kept();
    assert_eq!(
        (blocks, live),
        (named(&list) + 1, named(&list)),
        "the part is stored, not live: the host frees it at its time"
    );
    // A day and a second later by the host's clock, at any request: it is gone, with nobody asking for it.
    NODE.with(|n| n.borrow_mut().now_ms = NOW + 24 * 3_600_000 + 1000);
    assert_eq!(page.files().len(), 2);
    let (blocks, live) = kept();
    assert_eq!((blocks, live), (named(&list), named(&list)));

    // ---- A FILE REPLACED: the person is asked BEFORE it is sent; "no" sends nothing and changes nothing.
    let newer = bytes_of(900_000, 12);
    played::ANSWER.with(|a| *a.borrow_mut() = 1);
    let sent = outside();
    let no = page.put("films/one.mp4", &newer, true);
    assert!(no.is_err_and(|why| why.contains("did not approve")));
    assert_eq!(asked(), 1);
    played::ASKED.with(|a| {
        let a = a.borrow();
        assert!(
            a[0].starts_with(&format!("Replace at {DOMAIN}?")) && a[0].contains("films/one.mp4"),
            "{}",
            a[0]
        );
    });
    let still = page.files();
    assert_eq!(page.read(&still[0]), movie);
    let _ = sent;
    played::ANSWER.with(|a| *a.borrow_mut() = 0);
    let put = page.put("films/one.mp4", &newer, true).unwrap();
    assert_eq!(put.parts, 1);
    let list = page.files();
    assert_eq!(page.read(&list[0]), newer);
    let (blocks, live) = kept();
    assert_eq!(
        (blocks, live),
        (named(&list), named(&list)),
        "THE THREE PARTS OF THE FILE REPLACED ARE GONE with the update that replaced them: no request was made for them"
    );

    // ---- A FILE REMOVED: asked; then gone, and its block with it.
    played::ANSWER.with(|a| *a.borrow_mut() = 1);
    let no = page.done("remove", &(DOMAIN.to_string(), "notes/a.txt".to_string()));
    assert!(no.is_err_and(|why| why.contains("did not approve")));
    assert_eq!(page.files().len(), 2);
    played::ANSWER.with(|a| *a.borrow_mut() = 0);
    page.done("remove", &(DOMAIN.to_string(), "notes/a.txt".to_string()))
        .unwrap();
    let list = page.files();
    assert_eq!(list.len(), 1);
    assert_eq!(kept(), (named(&list), named(&list)));

    // ---- A COPY BY PIN: a file another account keeps unsealed at this host, which this one may read. Its
    // entry is named in this account's list; the host pins its block for this account. NO BYTE OF IT IS SENT.
    let theirs = bytes_of(40_000, 30);
    let private = bytes_of(40_000, 31);
    let id = |bytes: &[u8]| wire::cid_bytes(0x55, &wire::sha256(bytes));
    NODE.with(|n| {
        let mut n = n.borrow_mut();
        n.readable
            .insert(wire::cid_text(&id(&theirs)), theirs.clone());
        n.private
            .insert(wire::cid_text(&id(&private)), private.clone());
    });
    let entry = |path: &str, bytes: &[u8]| HostFile {
        path: path.to_string(),
        size: bytes.len() as u64,
        cid: files::file_id(bytes),
        sealed_key: Vec::new(),
        parts: vec![id(bytes)],
        time_ms: 0,
        ..Default::default()
    };
    let sent = played::SENT.with(|n| *n.borrow());
    let put: Put = page
        .call(
            "copy",
            &(DOMAIN.to_string(), entry("copied/theirs.bin", &theirs)),
        )
        .unwrap();
    assert_eq!(put.cid, files::file_id(&theirs));
    let after = played::SENT.with(|n| *n.borrow());
    assert!(
        after - sent < 4_000,
        "only the lists and the order crossed ({} bytes), not the file's 40,000",
        after - sent
    );
    let list = page.files();
    assert_eq!(list.len(), 2);
    assert_eq!(
        page.read(&list[0]),
        theirs,
        "and it reads as this account's own"
    );
    assert_eq!(kept(), (named(&list), named(&list)));
    // One this account may not read, and one the host does not keep: the same answer, and nothing changed.
    for (path, bytes) in [
        ("copied/private.bin", &private),
        ("copied/nowhere.bin", &bytes_of(4_000, 32)),
    ] {
        let no: Result<Put, String> = page.call("copy", &(DOMAIN.to_string(), entry(path, bytes)));
        assert!(
            no.as_ref()
                .is_err_and(|why| why.contains("does not keep a block")),
            "{no:?}"
        );
    }
    assert_eq!(page.files().len(), 2);
    // A sealed entry is not copied by its ids (its key is another person's).
    let mut sealed = entry("copied/sealed.bin", &theirs);
    sealed.sealed_key = vec![1; 80];
    let no: Result<Put, String> = page.call("copy", &(DOMAIN.to_string(), sealed));
    assert!(no.is_err_and(|why| why.contains("sealed")));
    println!(
        "{} requests left by the way out; the person was asked {} times",
        outside(),
        asked()
    );
}

/// Who the host lets read a block: none, the owner alone.
fn level(id: &[u8]) -> Option<(u8, Vec<String>)> {
    NODE.with(|n| n.borrow().shared.get(&wire::cid_text(id)).cloned())
}
fn permissions() -> usize {
    NODE.with(|n| {
        n.borrow()
            .requests
            .iter()
            .filter(|r| r.contains("/permission"))
            .count()
    })
}
fn share(page: &mut Page, path: &str, read: u8, readers: &[&str]) -> Result<u32, String> {
    page.call(
        "share",
        &(
            DOMAIN.to_string(),
            path.to_string(),
            read,
            readers.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
        ),
    )
}

/// A SHARED FILE IS SHARED WHOLE (S1). The host knows no file, only blocks,
/// each with its own level: sharing gives the level to EVERY block the file
/// names (a folder: every file's), the list remembers it, and a file changed
/// afterwards has its new blocks adopted WITH the level, in the root order
/// itself: no permission order follows, so there is no moment at which a
/// block is named and not readable by the file's readers.
#[test]
fn a_shared_file_is_shared_whole_and_stays_shared_when_it_changes() {
    use wire::read::{LIST, PUBLIC, SIGNED_IN};
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "ipfs");
    NODE.with(|n| n.borrow_mut().quota = 64 << 20);
    broker::login(plugin, "alice", "ipfs", CHAIN_HEX);
    let mut page = Page { next: 100 };
    let ids = |file: &HostFile| xfiles_client::named(std::slice::from_ref(file), &[]);
    let find =
        |list: &[HostFile], path: &str| list.iter().find(|f| f.path == path).unwrap().clone();
    let bob = || vec!["bob".to_string()];

    let movie = bytes_of(2 * files::CHUNK + 4321, 3);
    page.put("films/one.mp4", &movie, true).unwrap();
    page.put("docs/a.txt", &bytes_of(70_000, 4), false).unwrap();
    page.put("docs/deep/b.txt", &bytes_of(50_000, 5), false)
        .unwrap();
    page.put("docs-other.txt", &bytes_of(40_000, 6), false)
        .unwrap();
    page.put("own.txt", &bytes_of(30_000, 7), false).unwrap();
    let list = page.files();
    assert!(list.iter().all(|f| f.read == 0 && f.readers.is_empty()));
    assert!(NODE.with(|n| n.borrow().shared.is_empty()));

    // ---- A SEALED FILE OF THREE PARTS, with bob: every part, in one permission order; the list says so.
    assert_eq!(share(&mut page, "films/one.mp4", LIST, &["bob"]), Ok(1));
    assert_eq!(permissions(), 1);
    let list = page.files();
    let film = find(&list, "films/one.mp4");
    assert_eq!(
        (film.read, film.readers.clone(), film.parts.len()),
        (LIST, bob(), 3)
    );
    for part in &film.parts {
        assert_eq!(level(part), Some((LIST, bob())));
    }
    assert_eq!(
        NODE.with(|n| n.borrow().shared.len()),
        3,
        "and nothing else"
    );

    // ---- THE FILE CHANGES: its new parts are bob's to read FROM THE UPDATE THAT NAMES THEM. No permission
    // order is sent; the parts it no longer names are gone, their levels with them.
    let newer = bytes_of(files::CHUNK + 999, 12);
    page.put("films/one.mp4", &newer, true).unwrap();
    assert_eq!(permissions(), 1, "the root order carried the level");
    let list = page.files();
    let now = find(&list, "films/one.mp4");
    assert_eq!(
        (now.read, now.readers.clone(), now.parts.len()),
        (LIST, bob(), 2)
    );
    assert!(now.parts.iter().all(|part| !film.parts.contains(part)));
    for part in &now.parts {
        assert_eq!(level(part), Some((LIST, bob())));
    }
    assert_eq!(NODE.with(|n| n.borrow().shared.len()), 2);
    assert_eq!(kept(), (named(&list), named(&list)));

    // ---- A FOLDER, two levels deep, with anybody signed in: every file under it, and no file beside it
    // (`docs-other.txt` only begins the same).
    assert_eq!(share(&mut page, "docs", SIGNED_IN, &[]), Ok(2));
    let list = page.files();
    for path in ["docs/a.txt", "docs/deep/b.txt"] {
        let file = find(&list, path);
        assert_eq!(file.read, SIGNED_IN);
        for id in ids(&file) {
            assert_eq!(level(&id), Some((SIGNED_IN, vec![])), "{path}");
        }
    }
    for path in ["docs-other.txt", "own.txt"] {
        let file = find(&list, path);
        assert_eq!(file.read, 0);
        for id in ids(&file) {
            assert_eq!(level(&id), None, "{path}");
        }
    }

    // ---- PUBLIC, I PAY: asked, with the name, the host, and that the person pays for every read. "No" changes
    // nothing and sends nothing.
    let (before, sent) = (asked(), outside());
    played::ANSWER.with(|a| *a.borrow_mut() = 1);
    let no = share(&mut page, "own.txt", PUBLIC, &[]);
    assert!(no.is_err_and(|why| why.contains("did not approve")));
    played::ANSWER.with(|a| *a.borrow_mut() = 0);
    played::ASKED.with(|a| {
        let a = a.borrow();
        let question = a.last().unwrap();
        assert!(
            question.starts_with("Make own.txt public?")
                && question.contains("own.txt (30000 bytes)")
                && question.contains("You pay hosta for every read"),
            "{question}"
        );
    });
    assert_eq!(asked(), before + 1);
    let _ = sent;
    assert_eq!(find(&page.files(), "own.txt").read, 0);
    assert_eq!(share(&mut page, "own.txt", PUBLIC, &[]), Ok(1));
    let own = find(&page.files(), "own.txt");
    assert_eq!(own.read, PUBLIC);
    for id in ids(&own) {
        assert_eq!(level(&id), Some((PUBLIC, vec![])));
    }

    // ---- TAKEN BACK: every block is the owner's alone again, and the list says so. (No question: nobody else
    // pays, and nothing is lost.)
    let before = asked();
    assert_eq!(share(&mut page, "films/one.mp4", 0, &[]), Ok(1));
    assert_eq!(share(&mut page, "docs", 0, &[]), Ok(2));
    assert_eq!(asked(), before);
    let list = page.files();
    assert!(list.iter().all(|f| (f.read != 0) == (f.path == "own.txt")));
    assert_eq!(
        NODE.with(|n| n.borrow().shared.len()),
        ids(&own).len(),
        "only the public file's blocks are anybody else's to read"
    );
    // A file put where an unshared one was stays the owner's alone.
    page.put("films/one.mp4", &bytes_of(5_000, 13), true)
        .unwrap();
    let film = find(&page.files(), "films/one.mp4");
    assert_eq!((film.read, level(&film.parts[0])), (0, None));

    // ---- WHO A FILE IS SHARED WITH IS NEVER THE PAGE'S WORD IN AN ENTRY: a copy named with a level in it is the
    // owner's alone.
    let theirs = bytes_of(9_000, 31);
    let id = wire::cid_bytes(0x55, &wire::sha256(&theirs));
    NODE.with(|n| {
        n.borrow_mut()
            .readable
            .insert(wire::cid_text(&id), theirs.clone())
    });
    let entry = HostFile {
        path: "copied.bin".into(),
        size: theirs.len() as u64,
        cid: files::file_id(&theirs),
        parts: vec![id.clone()],
        read: PUBLIC,
        ..Default::default()
    };
    let _: Put = page.call("copy", &(DOMAIN.to_string(), entry)).unwrap();
    assert_eq!(
        (find(&page.files(), "copied.bin").read, level(&id)),
        (0, None)
    );

    // ---- What is no level, no file, no account.
    let sends = permissions();
    for (path, read, readers, why) in [
        ("nothing.txt", SIGNED_IN, &[][..], "not in your files"),
        ("doc", SIGNED_IN, &[], "not in your files"),
        ("own.txt", 9, &[], "who may read"),
        ("own.txt", LIST, &[], "1 to 64 accounts"),
        ("own.txt", SIGNED_IN, &["bob"], "1 to 64 accounts"),
        ("own.txt", LIST, &["Not A Name"], "not an account"),
    ] {
        let no = share(&mut page, path, read, readers);
        assert!(no.as_ref().is_err_and(|said| said.contains(why)), "{no:?}");
    }
    assert_eq!(permissions(), sends);

    // ---- Nobody but the app's own page.
    let no: Result<u32, String> = page.call_from(
        "chat/view",
        "chat",
        "share",
        &(
            DOMAIN.to_string(),
            "own.txt".to_string(),
            0u8,
            Vec::<String>::new(),
        ),
    );
    assert!(no.is_err_and(|why| why.contains("own page only")));
}

/// THE FAULTS THIS CATCHES: a file put into a folder the account shared
/// is the owner's alone until the folder is shared again (the level not
/// remembered, or remembered only in this page's memory and not in the
/// sealed list); or it is shared by a permission order sent AFTER the
/// root update (a moment in which the root names a block its readers are
/// refused); or a file BESIDE the folder, or in a folder since taken
/// back, is shared with it.
#[test]
fn a_file_put_into_a_shared_folder_takes_the_folders_level() {
    use wire::read::{LIST, SIGNED_IN};
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "ipfs");
    NODE.with(|n| n.borrow_mut().quota = 64 << 20);
    broker::login(plugin, "alice", "ipfs", CHAIN_HEX);
    played::CLOCK.with(|c| c.set(NOW));
    let mut page = Page { next: 100 };
    let ids = |file: &HostFile| xfiles_client::named(std::slice::from_ref(file), &[]);
    let find =
        |list: &[HostFile], path: &str| list.iter().find(|f| f.path == path).unwrap().clone();
    let bob = || vec!["bob".to_string()];
    let mut seed = 40;
    let mut put = |page: &mut Page, path: &str| {
        seed += 1;
        page.put(path, &bytes_of(20_000 + seed as usize, seed), false)
            .unwrap();
        find(&page.files(), path)
    };

    put(&mut page, "docs/a.txt");
    put(&mut page, "docs/deep/b.txt");
    assert_eq!(share(&mut page, "docs", SIGNED_IN, &[]), Ok(2));
    let sent = permissions();

    // ---- A LATER SESSION (the page's store is opened anew: what it knows of the folder is what the sealed list
    // at the host says). The new file's blocks are anybody's signed in FROM THE UPDATE THAT NAMES THEM.
    broker::set_now(NOW + 21 * 60 * 1000);
    played::CLOCK.with(|c| c.set(NOW + 21 * 60 * 1000));
    let new = put(&mut page, "docs/new.txt");
    assert_eq!((new.read, new.readers.len()), (SIGNED_IN, 0));
    for id in ids(&new) {
        assert_eq!(level(&id), Some((SIGNED_IN, vec![])));
    }
    assert_eq!(permissions(), sent, "the root order carried the level");
    // Beside the folder, and in one whose name only begins the same: the owner's alone.
    for path in ["beside.txt", "docs-other/x.txt", "doc"] {
        let file = put(&mut page, path);
        assert_eq!((file.read, level(&ids(&file)[0])), (0, None), "{path}");
    }

    // ---- A FOLDER INSIDE IT, SHARED OTHERWISE: the nearest folder's level is the file's.
    assert_eq!(share(&mut page, "docs/deep", LIST, &["bob"]), Ok(1));
    let deep = put(&mut page, "docs/deep/c.txt");
    assert_eq!((deep.read, deep.readers.clone()), (LIST, bob()));
    assert_eq!(level(&ids(&deep)[0]), Some((LIST, bob())));
    assert_eq!(put(&mut page, "docs/new2.txt").read, SIGNED_IN);

    // ---- A FILE's own level, said after the folder's, stays the file's when the file changes.
    assert_eq!(share(&mut page, "docs/a.txt", 0, &[]), Ok(1));
    let a = put(&mut page, "docs/a.txt");
    assert_eq!((a.read, level(&ids(&a)[0])), (0, None));

    // ---- THE FOLDER TAKEN BACK: every file in it, and what is put there afterwards (the folder inside it is
    // forgotten with it).
    let files = page
        .files()
        .iter()
        .filter(|f| f.path.starts_with("docs/"))
        .count() as u32;
    assert_eq!(share(&mut page, "docs", 0, &[]), Ok(files));
    assert!(NODE.with(|n| n.borrow().shared.is_empty()));
    broker::set_now(NOW + 50 * 60 * 1000);
    played::CLOCK.with(|c| c.set(NOW + 50 * 60 * 1000));
    for path in ["docs/later.txt", "docs/deep/later.txt"] {
        let file = put(&mut page, path);
        assert_eq!((file.read, level(&ids(&file)[0])), (0, None), "{path}");
    }

    // ---- A FOLDER WITH NO FILE LEFT IS NO FOLDER: one made again under the name starts the owner's alone.
    put(&mut page, "tmp/one.txt");
    assert_eq!(share(&mut page, "tmp", SIGNED_IN, &[]), Ok(1));
    page.done("remove", &(DOMAIN.to_string(), "tmp/one.txt".to_string()))
        .unwrap();
    let again = put(&mut page, "tmp/two.txt");
    assert_eq!((again.read, level(&ids(&again)[0])), (0, None));
}

/// THE FAULT THIS CATCHES: a question too long to be read whole (over
/// 240 plain characters), or one cut where the person would have read
/// which file it is. With the longest path, domain and name.
#[test]
fn every_question_is_short_and_names_the_file() {
    use xfiles_client::page::{delete_text, public_text, replace_text, QUESTION};
    let path = format!("{}/the-end.txt", "folder/".repeat(140));
    let domain = format!("{}.example", "sub.".repeat(60));
    for text in [
        replace_text(&path, &domain, "this one"),
        replace_text(&path, &domain, "the copy"),
        delete_text(&path, &domain),
        public_text(&path, None, u64::MAX, "abcdefghij", &domain),
        public_text(&path, Some(1), u64::MAX, "abcdefghij", &domain),
        public_text(&path, Some(1_000_000), u64::MAX, "abcdefghij", &domain),
    ] {
        assert!(
            text.chars().count() <= QUESTION,
            "{}: {text}",
            text.chars().count()
        );
        assert!(
            text.contains("the-end.txt") && text.contains(".example"),
            "{text}"
        );
    }
    // A short one is said whole.
    assert_eq!(
        delete_text("docs/a.txt", "files.example"),
        "docs/a.txt will no longer be kept at files.example. This cannot be undone."
    );
    assert!(public_text("docs", Some(3), 10, "hosta", "files.example")
        .contains("the 3 files in docs (10 bytes) at files.example. You pay hosta for every read"));
}
