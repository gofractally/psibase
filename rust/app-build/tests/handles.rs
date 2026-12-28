//! THE READER'S RULE FOR A HANDLE IS THE FILE STORE'S. The reader of
//! `app.toml` reaches nothing of the machine and so carries no code of
//! the file store: it holds a library's `handle` to the form of one by
//! lines of its own. Here those lines are held to the file store's
//! (`ipfs_core::Cid::parse`): over handles the file store makes, and
//! over every one of them changed in one place, the two say the same of
//! each text.

use ipfs_core::Cid;

/// Whether the reader takes `text` as a library's handle.
fn the_reader_takes(text: &str) -> bool {
    let description =
        format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\nhandle = \"{text}\"\n");
    match app_reader::read(description.as_bytes(), ["service/a.cpp"], &|_| None) {
        Ok(_) => true,
        Err(fault) => {
            let said = fault.to_string();
            assert!(
                said.starts_with("app.toml line 5: [lib.z] handle is "),
                "{text}: {said}"
            );
            false
        }
    }
}

/// The text of a content id of these bytes, as the file store writes
/// one, whatever the bytes are.
fn written(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut out = String::from("b");
    let (mut held, mut bits) = (0u32, 0u32);
    for byte in bytes {
        held = (held << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(LETTERS[((held >> bits) & 31) as usize] as char);
        }
        held &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(LETTERS[((held << (5 - bits)) & 31) as usize] as char);
    }
    out
}

#[test]
fn the_readers_rule_for_a_handle_is_the_file_stores() {
    // handles the file store makes: of no bytes, of a few, of a node,
    // and with digests of every bit set and of none
    let made: Vec<String> = [
        ipfs_core::handle_of(b""),
        ipfs_core::handle_of(b"the archive of a library"),
        Cid::node(ipfs_core::sha256(b"a node")),
        Cid::raw([0xff; 32]),
        Cid::node([0; 32]),
    ]
    .iter()
    .map(Cid::to_string)
    .collect();
    let mut texts: Vec<String> = made.clone();
    for handle in &made {
        assert_eq!(written(&Cid::parse(handle).unwrap().to_bytes()), *handle);
        // each character in turn made another: letters and digits that
        // are of the alphabet and that are not, capitals, and marks
        for at in 0..handle.len() {
            for other in "abcqrz27".chars().chain("0189ABZ-_=. \u{e9}".chars()) {
                let mut changed = handle.clone();
                changed.replace_range(at..at + 1, &other.to_string());
                texts.push(changed);
            }
        }
        // shorter and longer
        texts.push(handle[..58].to_string());
        texts.push(handle[..1].to_string());
        texts.push(format!("{handle}a"));
        texts.push(format!("{handle}{handle}"));
        texts.push(handle.to_uppercase());
    }
    // content ids that are not the file store's: another kind of node,
    // another hash, another version, a digest said to be longer, a
    // digest of another length
    let digest = [7u8; 32];
    for head in [
        [1, 0x71, 0x12, 0x20],
        [1, 0x72, 0x12, 0x20],
        [1, 0x55, 0x13, 0x20],
        [1, 0x70, 0x1b, 0x20],
        [0, 0x55, 0x12, 0x20],
        [2, 0x70, 0x12, 0x20],
        [1, 0x55, 0x12, 0x21],
        [1, 0x55, 0x12, 0x1f],
    ] {
        texts.push(written(&[&head[..], &digest[..]].concat()));
    }
    texts.push(written(
        &[&[1, 0x55, 0x12, 0x20][..], &digest[..31]].concat(),
    ));
    texts.push(written(
        &[&[1, 0x55, 0x12, 0x20][..], &digest[..], &[0][..]].concat(),
    ));
    // and texts that are no content id at all
    for text in [
        "main",
        "8f02ff853b88477a760df9c963a3feea8fa057328f50ebdb94a7be6886b862cd",
        "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG",
        "https://example.invalid/z.tar.gz",
        " ",
    ] {
        texts.push(text.to_string());
    }

    let (mut taken, mut refused) = (0, 0);
    for text in &texts {
        let the_file_store_takes = Cid::parse(text).is_some();
        assert_eq!(
            the_reader_takes(text),
            the_file_store_takes,
            "`{text}`: the reader and the file store differ"
        );
        if the_file_store_takes {
            taken += 1;
        } else {
            refused += 1;
        }
    }
    // (both answers were met, many times: a character of the digest
    // made another letter of the alphabet is another handle)
    assert!(
        taken > 500 && refused > 500,
        "{taken} taken, {refused} refused"
    );
}
