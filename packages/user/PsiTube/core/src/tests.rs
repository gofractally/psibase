use super::*;

fn piece(seed: u8, len: usize) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

fn sample() -> (VideoManifest, Vec<u8>, Vec<Vec<u8>>) {
    let init = piece(0, 700);
    let pieces = vec![piece(1, 250_000), piece(2, 100_000)];
    let r = rendition("avc1.4d401e,mp4a.40.2", 640, 360, &init, &[(&pieces[0], 2000), (&pieces[1], 1500)]);
    (VideoManifest { version: VERSION, renditions: vec![r] }, init, pieces)
}

#[test]
fn a_manifest_goes_through_pssz_and_back_and_is_opened_only_as_its_own_block() {
    let (manifest, _, _) = sample();
    let bytes = pack(&manifest).unwrap();
    let cid = Cid::of_chunk(&bytes).to_bytes();
    assert_eq!(open(&cid, &bytes).unwrap(), manifest);
    // One changed byte: not the block.
    let mut wrong = bytes.clone();
    *wrong.last_mut().unwrap() ^= 1;
    assert_eq!(open(&cid, &wrong).unwrap_err(), "the manifest is not the block its id names");
    // A block that is its id's and is no manifest.
    let junk = piece(9, 50);
    assert_eq!(open(&Cid::of_chunk(&junk).to_bytes(), &junk).unwrap_err(), "the manifest's block is not a manifest");
    // A file's id (dag-pb) over the same digest is not a block's.
    let file = Cid::node(Cid::of_chunk(&bytes).digest).to_bytes();
    assert!(open(&file, &bytes).is_err());
}

#[test]
fn a_rendition_names_each_piece_by_its_own_id_and_counts_the_peak() {
    let (manifest, init, pieces) = sample();
    let r = &manifest.renditions[0];
    assert_eq!(r.bandwidth, 1_000_000, "250,000 bytes in 2 s");
    assert!(is_block(&r.init, &init));
    assert!(is_block(&r.segments[0].cid, &pieces[0]) && is_block(&r.segments[1].cid, &pieces[1]));
    assert!(!is_block(&r.segments[0].cid, &pieces[1]));
    assert_eq!(named(r), vec![r.init, r.segments[0].cid, r.segments[1].cid]);
    assert!(names(&manifest, &r.init) && names(&manifest, &r.segments[1].cid));
    assert!(!names(&manifest, &Cid::of_chunk(b"another").to_bytes()));
    assert_eq!((duration_ms(r), media_bytes(r)), (3500, 350_000));
}

#[test]
fn a_manifest_gives_exactly_this_playlist() {
    let (manifest, _, _) = sample();
    let r = &manifest.renditions[0];
    let id = |cid: &[u8]| raw_id(cid).unwrap().to_string();
    assert_eq!(
        playlist(&manifest, 0, "https://psitube.example").unwrap(),
        format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n\
             #EXT-X-MAP:URI=\"https://psitube.example/_block/{}\"\n\
             #EXTINF:2.000,\nhttps://psitube.example/_block/{}\n\
             #EXTINF:1.500,\nhttps://psitube.example/_block/{}\n\
             #EXT-X-ENDLIST\n",
            id(&r.init),
            id(&r.segments[0].cid),
            id(&r.segments[1].cid)
        )
    );
    assert_eq!(playlist(&manifest, 1, "https://psitube.example").unwrap_err(), "no such rendition");
}

#[test]
fn a_segment_over_one_block_is_refused_and_at_the_bound_it_is_taken() {
    let (mut manifest, _, _) = sample();
    manifest.renditions[0].segments[0].bytes = MAX_BLOCK;
    assert!(faults(&manifest).is_empty());
    manifest.renditions[0].segments[0].bytes = MAX_BLOCK + 1;
    assert_eq!(faults(&manifest), vec!["rendition 0 segment 0: 1040001 bytes is not 1 to 1040000"]);
    assert!(pack(&manifest).is_err() && playlist(&manifest, 0, "https://a.example").is_err());
}

#[test]
fn what_is_not_a_playable_record_is_refused_with_its_reason() {
    let (good, _, _) = sample();
    let bad = |change: &dyn Fn(&mut VideoManifest)| {
        let mut m = good.clone();
        change(&mut m);
        faults(&m).join("; ")
    };
    assert_eq!(bad(&|m| m.version = 2), "version 2 is not 1");
    assert_eq!(bad(&|m| m.renditions.clear()), "0 renditions is not 1 to 8");
    assert_eq!(bad(&|m| m.renditions[0].codecs = "avc1\"\n#EXT-X-KEY".into()), "rendition 0: codecs");
    assert_eq!(bad(&|m| m.renditions[0].width = 0), "rendition 0: size");
    assert_eq!(bad(&|m| m.renditions[0].segments.clear()), "rendition 0: no segments");
    assert_eq!(bad(&|m| m.renditions[0].segments[1].duration_ms = 0), "rendition 0 segment 1: duration");
    assert_eq!(bad(&|m| m.renditions[0].init = [3; 36]), "rendition 0: init is not a raw block's id");
    // A file's id where a block's must be.
    assert_eq!(
        bad(&|m| m.renditions[0].segments[0].cid = Cid::node([7; 32]).to_bytes()),
        "rendition 0 segment 0: not a raw block's id"
    );
    // Many faults are said up to a number, not 23,000 times.
    let many = bad(&|m| {
        let s = Segment { cid: [0; 36], bytes: 0, duration_ms: 0 };
        m.renditions[0].segments = vec![s; 1000];
    });
    assert!(many.ends_with("…") && many.matches("segment").count() < 20);
}

#[test]
fn a_playlist_is_made_only_for_an_origin() {
    let (manifest, _, _) = sample();
    for origin in ["https://psitube.example", "http://127.0.0.1:8000", "https://psitube.net-1.example:8443"] {
        let text = playlist(&manifest, 0, origin).unwrap();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let id = line.strip_prefix(origin).and_then(|l| l.strip_prefix("/_block/")).unwrap();
            assert!(Cid::parse(id).is_some_and(|c| c.is_raw()));
        }
    }
    for origin in [
        "https://psitube.example/",
        "https://psitube.example/path",
        "https://psitube.example?x",
        "https://psitube.example\n#EXT-X-KEY:METHOD=AES-128",
        "https://user@psitube.example",
        "https://",
        "ftp://psitube.example",
        "psitube.example",
        "https://psitube.example:",
        "https://psitube.example:80a",
        "https://PsiTube.example",
    ] {
        assert_eq!(playlist(&manifest, 0, origin).unwrap_err(), "not an origin", "{origin:?}");
    }
}

#[test]
fn twenty_three_hours_of_video_fit_one_manifest_block() {
    let cid = Cid::of_chunk(b"x").to_bytes();
    let segments = vec![Segment { cid, bytes: 500_000, duration_ms: 4000 }; 21_000];
    let manifest = VideoManifest {
        version: VERSION,
        renditions: vec![Rendition { codecs: "avc1.4d401e".into(), width: 1280, height: 720, bandwidth: 1_000_000, init: cid, segments }],
    };
    let bytes = pack(&manifest).unwrap();
    // As psio packs it: 49 bytes a segment (44 of fields), so one block names about 21,200.
    assert_eq!(bytes.len() / 21_000, 49);
    assert!(bytes.len() <= MAX_BLOCK as usize);
    let mut more = manifest.clone();
    let one = more.renditions[0].segments[0].clone();
    more.renditions[0].segments.extend(vec![one; 400]);
    assert!(pack(&more).unwrap_err().contains("more than one block"));
}
