//! Frames a C++ psinode 0.29.0 sent, one of each message type: the
//! smallest of a capture made by `psinode-difftest` (cluster scenario; see
//! `rust/node/psinode-difftest/NOTES.md`), listed by `p2p-dump samples`.
//!
//! For each: the Rust codec decodes it, encodes it back to the same bytes,
//! and prints it the way the C++ node logged it. The larger tests, over
//! whole captures, are in `psinode-difftest`.

use psinode_net::*;

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// (C++ struct name, whether the frame was the content of a routing
/// envelope, the frame in hex, the C++ log text or "" for service messages)
const FRAMES: &[(&str, bool, &str, &str)] = &[
    (
        "BlockHeaderMessage",
        false,
        "2c04000000040000000800000008000000b40000000800000008000000a80000009c0000000000000d0a102589d51b1dda20a73498558cbbadc93308fdac94547c68835ba70e00000000c1e805a2610600005bb9fde21e9804010000000c00000045553709372916884f06e37c53d7fc1a55cc1cc78c2abc5fc03008fea9e5cc19be631d99d5a5d1bfe7ff07ad1ed2b833f376948b0afe2786b6abf1c0a6fb2cd30000000000000000000000000000000000000000000000000000000000000000",
        "block header: term=1 leader=a id=0000000EBBFD0F101DB279D00B7159DBCC2ECF9D6C05657C14F952F58805D4B5 blocknum=14 irreversible=12",
    ),
    (
        "BlockMessage",
        false,
        "2204000000040000000800000008000000090100000800000008000000a80000009c00000000000009aba5c91ac883a665908d81e3d9ccd7f7397931ddb56e5d80f6b010270a00000000b8ab05a2610600005bb9fde21e9804010000000a00000002c86e92fad3b7629c52aec21a354f02bc97da3c1b4652113aff1e6e256be79ec8d93e2e92f3047b7db8c3581cd6949644b68dd2fd7055470a59121fef9890300000000000000000000000000000000000000000000000000000000000000000040000000c0000000c0000004c0000004c00000017000000e1cf0f6b0000000000000000000000170000003c000000040000001c0000000000000000000000008c95ac26bcac0d607e5fed5fe000001c0000000001",
        "block: term=1 leader=a id=0000000A914DE485A14F1423809F58E86D5C640CF9F9C6838EE38D287FE3B6AB blocknum=10 irreversible=10",
    ),
    (
        "CheckDuplicatesMessage",
        false,
        "4300",
        "",
    ),
    (
        "CommitMessage",
        false,
        "27080000007c000000000000260f0564ef2052ac8bba8263454cffd002cb4488ffb7f4f602098bf936006dde96435883052c0000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a03220002a9691bfe6a026158226b03d949bbeff43070975d814197af1016031553e1a3e1b6e0f552359ea461f080cc658918d82539c26739d781a600ca6c127444672188029e3dc158efb5cf366b6e981f633387311a83a4029c6d3310855d1bcf83dcc9",
        "commit: id=000000260F0564EF2052AC8BBA8263454CFFD002CB4488FFB7F4F602098BF936 producer=c",
    ),
    (
        "CommitMessage",
        true,
        "27080000007c00000000000015cade28c21d22348bf089cb300cf8aeaefb76cf587e9c0d7a614e7590005bb9fde21e98042c0000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a032200026e2993b707e49801046bb9fb3641dae7befe1e2f80cace0b78b2b89e1acb91cac92167f6d214994b490796f4a995421f2004d69e79567a5a14e83f11752dd2071ed708c681ee72a62063e70f00d3397f4565f1d4c6c3ac686d53f6cacb254495",
        "commit: id=00000015CADE28C21D22348BF089CB300CF8AEAEFB76CF587E9C0D7A614E7590 producer=a",
    ),
    (
        "ConfirmMessage",
        true,
        "230800000068000000140000000100000000e44b4a93bb0d050c000000140000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a0322000299e1cd646a2f359afb258c67acf7e6ba6c04a469615951de98d7da7144329d75a3713e56d179fb9753ad5bbbddf97c8ea4d6ec93beb235ff9568d53b3dda7b087add14d9e41d781aa45ea6f7d1ba1f38da095f8459a51519b97a82ee99fd0567",
        "confirm: term=1 follower=b blocknum=12",
    ),
    (
        "HelloRequest",
        false,
        "2002020124000000000000000000000000000000000000000000000000000000000000000001000000",
        "hello: id=0000000000000000000000000000000000000000000000000000000000000000 blocknum=1",
    ),
    (
        "HostnamesMessage",
        false,
        "420400000004000000080000000900000062707369626173652e6c6f63616c686f7374",
        "",
    ),
    (
        "IdMessage",
        false,
        "400c63fedf26190104dd03000000",
        "",
    ),
    (
        "InitMessage",
        false,
        "010400000000",
        "init: version=0",
    ),
    (
        "PrepareMessage",
        false,
        "2608000000800000002c00000000000015cade28c21d22348bf089cb300cf8aeaefb76cf587e9c0d7a614e759000e44b4a93bb0d052c0000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a0322000299e1cd646a2f359afb258c67acf7e6ba6c04a469615951de98d7da7144329d756daeb41b66ac627b4579d1d0e1fdbe8a2727badfeb61668ffdc1ffb65eefbed431376bd421bf1c6881abebbf06b069f330945097193a7c2becf9a2d5957ec0a0",
        "prepare: id=00000015CADE28C21D22348BF089CB300CF8AEAEFB76CF587E9C0D7A614E7590 producer=b",
    ),
    (
        "PrepareMessage",
        true,
        "2608000000800000002c00000000000015cade28c21d22348bf089cb300cf8aeaefb76cf587e9c0d7a614e759000e44b4a93bb0d052c0000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a0322000299e1cd646a2f359afb258c67acf7e6ba6c04a469615951de98d7da7144329d756daeb41b66ac627b4579d1d0e1fdbe8a2727badfeb61668ffdc1ffb65eefbed431376bd421bf1c6881abebbf06b069f330945097193a7c2becf9a2d5957ec0a0",
        "prepare: id=00000015CADE28C21D22348BF089CB300CF8AEAEFB76CF587E9C0D7A614E7590 producer=b",
    ),
    (
        "RequestRoutesMessage",
        false,
        "0600",
        "request routes",
    ),
    (
        "RequestViewMessage",
        false,
        "2900",
        "request view",
    ),
    (
        "RequestVoteRequest",
        true,
        "24080000006c0000001800000002000000006dde96435883053200000001000000180000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a03220002a9691bfe6a026158226b03d949bbeff43070975d814197af1016031553e1a3e186329544e98f19cac83a31953407d4120596b726ab4edc8e989a143a30dbc2593f315fa4a833ac7482a6c0bcb6dbff2ee38fb2cc89e1fa15f28fe60a4b33f2a0",
        "request vote: term=2 candidate=c",
    ),
    (
        "RequestVoteResponse",
        true,
        "25080000006d0000001900000002000000006dde9643588305005bb9fde21e980401190000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a032200026e2993b707e49801046bb9fb3641dae7befe1e2f80cace0b78b2b89e1acb91ca223daa80fbd72e03a5ba93f1be1bfe9f2f3d417cb7f664b623c11bd026b5aaf521d03b174d0195824ba13109c6134795d0894d71033a7dc49678d1333fbb01ac",
        "vote: term=2 candidate=c voter=a vote granted=1",
    ),
    (
        "RouteSeqnoRequest",
        false,
        "050c00f670e3f3f4f80501004000",
        "seqno request: d seqno=1 ttl=64",
    ),
    (
        "RouteUpdateMessage",
        false,
        "0414005bb9fde21e9804000000007f011a7f47db72cc",
        "route update: a seqno=0 metric=0",
    ),
    (
        "RoutingEnvelope",
        false,
        "030c000000005bb9fde21e98040c000000230800000068000000140000000100000000e44b4a93bb0d050c000000140000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a0322000299e1cd646a2f359afb258c67acf7e6ba6c04a469615951de98d7da7144329d75a3713e56d179fb9753ad5bbbddf97c8ea4d6ec93beb235ff9568d53b3dda7b087add14d9e41d781aa45ea6f7d1ba1f38da095f8459a51519b97a82ee99fd0567",
        "to a: confirm: term=1 follower=b blocknum=12",
    ),
    (
        "SnapshotVerifyMessage",
        false,
        "2d2800000000000037b0cee7c2a5407c22c2ca2fdae81b772955b85fa8055482c1c454d593280000006900000040916335aaef51a73df9fcf7402b2161d8dd7a05d059c6206eccd08b49237508db4e627c194d62b0bc0fb7abf0d7c24fab2af6e0c79c24c11ad8a83f8dd91add9f08000000a400000010000000006dde964358830510000000580000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a03220002a9691bfe6a026158226b03d949bbeff43070975d814197af1016031553e1a3e100427f51950c9581a9440759a0c6c20861519c222de4a5c663cfbc613ba8ddc531919491ba3929ffb1995258b96ffd4c881d1eeff62ed92e537786c04e4f2bec10000000005bb9fde21e980410000000580000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a032200026e2993b707e49801046bb9fb3641dae7befe1e2f80cace0b78b2b89e1acb91ca2fcf066d7d0a136d824e28ce00b25d907c43d919dd239674da3e9a597bd9eae46915fc7040f2e4942e6ecb88834bfe261f7998240827dd1971f90045f9ba16da",
        "snapshot verify: block=00000037B0CEE7C2A5407C22C2CA2FDAE81B772955B85FA8055482C1C454D593 nsig=2",
    ),
    (
        "StateChecksumMessage",
        false,
        "2a2800000000000016855c475ec073b288a5b421c36d234f288cc635fb2e029b066a9d8cb0280000006900000040a2006a30d41cc70a10247f273f077cc97219b484293a3803d0529f8b60b08245d1fce156702e4ce20157444d0d42c331e8d341214a12483ffba1e1404d8cdf3010000000005bb9fde21e980410000000580000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a032200026e2993b707e49801046bb9fb3641dae7befe1e2f80cace0b78b2b89e1acb91ca01911d7549029b93e08a31a4211c3d10ed1967dd506d23f09ef94c70465d1cd67b7b5a25982636b9551fe586464b8f90f3101cec13f53eb40773feb3044ec29d",
        "state checksum: id=00000016855C475EC073B288A5B421C36D234F288CC635FB2E029B066A9D8CB0 producer=a service=A2006A30D41CC70A10247F273F077CC97219B484293A3803D0529F8B60B08245 native=D1FCE156702E4CE20157444D0D42C331E8D341214A12483FFBA1E1404D8CDF30",
    ),
    (
        "ViewChangeMessage",
        false,
        "28080000008c0000003800000001000000005bb9fde21e980438000000000000000000000000000000000000000000000000000000000000000000000000000000800000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a032200026e2993b707e49801046bb9fb3641dae7befe1e2f80cace0b78b2b89e1acb91ca006abae93508b2f24d65e01d0339bb0b715803fe1b6681ab5a5bfdb68c35b75d19389e9f80bdf5074d89633c423dac1da2cb356a5ce2856043cea32d19159e01",
        "view change: term=1 producer=a prepared=0000000000000000000000000000000000000000000000000000000000000000",
    ),
    (
        "WasmProducerMessage",
        true,
        "4008000000dc0000001000000010000000005bb9fde21e9804880000001c00000000549c8fba633108018c95ac26bcac0d51f7fb20000000001c000000040000000400000008000000080000004c00000017000000f5cf0f6b00000000b4235ead0000141700000040000000040000001c000000008c95ac26bcac0d008c95ac26bcac0d5bb0a45bcf5fdc001c00000004020000000c00000000fc0547810e700e0c0000003036301006072a8648ce3d020106052b8104000a032200026e2993b707e49801046bb9fb3641dae7befe1e2f80cace0b78b2b89e1acb91ca4a930adddf9750bc1a4edeeb237889a0fdb211a649de3189b07d9d31b97be4980fced4e4dc8da8c0e09babc7f44fe9a9c8a9493b0d86cfc5a74d35c7843c61b5",
        "wasm prod: producer=a",
    ),
];

#[test]
fn golden_frames_round_trip() {
    for (name, enveloped, hex, text) in FRAMES {
        let frame = unhex(hex);
        if *enveloped {
            // The content of an envelope goes through the native table
            // whatever its type.
            let message = decode_native(&frame).unwrap().unwrap();
            assert_eq!(message.name(), *name);
            assert_eq!(message.encode(), frame, "{}", name);
            assert_eq!(message.to_log_string(), *text, "{}", name);
            assert_eq!(message.type_(), frame[0]);
            continue;
        }
        match decode_frame(&frame).unwrap() {
            Frame::Native(message) => {
                assert_eq!(message.name(), *name);
                assert_eq!(message.encode(), frame, "{}", name);
                assert_eq!(message.to_log_string(), *text, "{}", name);
                assert_eq!(message.type_(), frame[0]);
            }
            Frame::Service(message) => {
                assert_eq!(message.name(), *name);
                assert_eq!(message.encode(), frame, "{}", name);
                assert_eq!(message.type_(), frame[0]);
            }
            Frame::Ignored(type_) => panic!("{}: type {} ignored", name, type_),
        }
    }
}

/// Every type of the native dispatch table has a golden frame, except the
/// snapshot part (the smallest captured is a megabyte), which is built here.
#[test]
fn every_native_type_is_covered() {
    let mut seen: Vec<u8> = FRAMES
        .iter()
        .map(|(_, _, hex, _)| unhex(hex)[0])
        .filter(|t| NATIVE_MESSAGE_TYPES.contains(t))
        .collect();
    let part = Message::SnapshotPart(SnapshotPartMessage {
        blockId: [7; 32],
        db: 2,
        lowKey: vec![0, 1],
        highKey: vec![],
        rows: vec![SnapshotItem {
            key: vec![0, 1, 0],
            value: vec![1, 2, 3],
        }],
    });
    let frame = part.encode();
    assert_eq!(frame[0], 43);
    assert_eq!(decode_frame(&frame), Ok(Frame::Native(part.clone())));
    assert_eq!(
        part.to_log_string(),
        format!("snapshot part: blockid={} nrows=1 db=2 [0001,)", "07".repeat(32))
    );
    seen.push(43);
    seen.sort();
    seen.dedup();
    assert_eq!(seen, NATIVE_MESSAGE_TYPES);
}

/// The first golden frames, byte by byte: what the framing and PSSZ rules
/// give for the simplest messages.
#[test]
fn simplest_frames_by_hand() {
    // type 1; an extensible record: fixed size 4 in one byte... as captured.
    let init = Message::Init(InitMessage { version: 0 }).encode();
    let captured = FRAMES.iter().find(|f| f.0 == "InitMessage").unwrap();
    assert_eq!(init, unhex(captured.2));
    let routes = Message::RequestRoutes(RequestRoutesMessage {}).encode();
    let captured = FRAMES.iter().find(|f| f.0 == "RequestRoutesMessage").unwrap();
    assert_eq!(routes, unhex(captured.2));
    let view = Message::RequestView(RequestViewMessage {}).encode();
    let captured = FRAMES.iter().find(|f| f.0 == "RequestViewMessage").unwrap();
    assert_eq!(view, unhex(captured.2));
    // A node with no chain says hello with a zero id and block number 1.
    let hello = Message::Hello(HelloRequest {
        xid: ExtendedBlockId {
            _id: [0; 32],
            _num: 1,
        },
        committed: true,
    });
    assert_eq!(hello.encode().len(), 41);
    assert_eq!(
        hello.to_log_string(),
        format!("hello: id={} blocknum=1", "0".repeat(64))
    );
}

#[test]
fn sequence_numbers_are_cyclic() {
    let a = SequenceNumber { value: 0xffff };
    let b = a.add(1);
    assert_eq!(b.value, 0);
    assert!(a.less(&b));
    assert!(!b.less(&a));
    assert!(!a.less(&a));
    let far = SequenceNumber { value: 0x8000 };
    assert!(!SequenceNumber { value: 0 }.less(&far));
    assert_eq!(
        RouteMetric { value: 0xfff0 }.add(&RouteMetric { value: 0x100 }),
        RouteMetric::INFINITE
    );
    assert_eq!(RouteMetric { value: 1 }.add(&RouteMetric { value: 2 }).value, 3);
}
