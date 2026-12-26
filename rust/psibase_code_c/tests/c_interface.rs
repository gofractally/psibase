//! The C interface gives, for every stream and stated size of the vector
//! file, the answer the file has; its texts are the library's; what it
//! hands out is what the library makes; and the header names the numbers
//! and the functions this crate has.

use psibase_code::NotCode;
use psibase_code_c::*;
use std::ffi::CStr;

fn vectors() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../doc/consensus/vectors/stored-code.json"
    ))
    .unwrap()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// `psibase_code_stored_module` as C calls it: the answer, and the module
/// where there is one (given back to the library here).
fn stored(code: &[u8], stated: u32) -> (i32, Option<Vec<u8>>) {
    let mut module = std::ptr::NonNull::<u8>::dangling().as_ptr();
    let answer =
        unsafe { psibase_code_stored_module(code.as_ptr(), code.len(), stated, &mut module) };
    if answer != OK {
        assert!(module.is_null(), "no module comes with a refusal");
        return (answer, None);
    }
    let bytes = unsafe { std::slice::from_raw_parts(module, stated as usize) }.to_vec();
    unsafe { psibase_code_free(module, stated as usize) };
    (answer, Some(bytes))
}

fn size(code: &[u8], limit: u64) -> (i32, u64) {
    let mut size = u64::MAX;
    let answer = unsafe { psibase_code_inflated_size(code.as_ptr(), code.len(), limit, &mut size) };
    (answer, size)
}

fn text(why: i32) -> Option<String> {
    let at = psibase_code_text(why);
    (!at.is_null()).then(|| unsafe { CStr::from_ptr(at) }.to_str().unwrap().to_string())
}

#[test]
fn every_stream_of_the_vectors_gets_the_files_answer() {
    let file = vectors();
    let limit = file["limit"].as_u64().unwrap();
    assert_eq!(u64::from(psibase_code_max_inflated()), limit);
    let (mut taken, mut refused) = (0, 0);
    for case in file["streams"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let code = unhex(case["code"].as_str().unwrap());
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                let stated = case["inflatedSize"].as_u64().unwrap();
                assert_eq!(size(&code, limit), (OK, stated), "{name}");
                let (answer, module) = stored(&code, stated as u32);
                assert_eq!(answer, OK, "{name}");
                assert_eq!(module.unwrap().len() as u64, stated, "{name}");
                // One byte more or less stated: refused, as another size.
                assert_eq!(stored(&code, stated as u32 + 1).0, 4, "{name}");
                if stated > 0 {
                    assert_eq!(stored(&code, stated as u32 - 1).0, 4, "{name}");
                    // Read with a limit one under its size: too large.
                    assert_eq!(size(&code, stated - 1), (3, 0), "{name}");
                }
                taken += 1;
            }
            "refused" => {
                let (answer, none) = size(&code, limit);
                assert!(answer == 1 || answer == 2, "{name}: {answer}");
                assert_eq!(none, 0, "{name}");
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(
        taken >= 9 && refused >= 12,
        "{taken} accepted, {refused} refused"
    );
}

#[test]
fn every_stated_size_of_the_vectors_gets_the_files_answer_and_its_text() {
    let file = vectors();
    let limit = file["limit"].as_u64().unwrap();
    let (mut taken, mut refused, mut above) = (0, 0, 0);
    for case in file["stated"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let code = unhex(case["code"].as_str().unwrap());
        let stated = u32::try_from(case["inflatedSize"].as_u64().unwrap()).unwrap();
        let (answer, module) = stored(&code, stated);
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(answer, OK, "{name}");
                // The module is the one the library gives.
                assert_eq!(
                    module,
                    psibase_code::stored_module(&code, stated).ok(),
                    "{name}"
                );
                taken += 1;
            }
            "refused" => {
                assert!((1..=5).contains(&answer), "{name}: {answer}");
                assert_ne!(answer, 3, "{name}: held to a stated size, never to a limit");
                // The text is the file's: the same in both nodes.
                assert_eq!(text(answer).as_deref(), case["why"].as_str(), "{name}");
                assert!(case["why"].is_string(), "{name}");
                if u64::from(stated) > limit {
                    assert_eq!(answer, 5, "{name}");
                    above += 1;
                }
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(
        taken >= 4 && refused >= 16 && above >= 3,
        "{taken}, {refused}, {above}"
    );
}

#[test]
fn the_texts_are_the_librarys_and_only_five_numbers_have_one() {
    let all = [
        NotCode::NotAStream,
        NotCode::BytesAfterTheEnd,
        NotCode::TooLarge,
        NotCode::OtherSize,
        NotCode::AboveTheLimit,
    ];
    for (at, why) in all.into_iter().enumerate() {
        let n = at as i32 + 1;
        assert_eq!(number(why), n);
        assert_eq!(answer(n), Some(why));
        assert_eq!(text(n).as_deref(), Some(why.text()));
        assert_eq!(why.to_string(), why.text());
    }
    for none in [OK, FAULT, 6, i32::MAX, i32::MIN] {
        assert_eq!(text(none), None, "{none}");
        assert_eq!(answer(none), None, "{none}");
    }
}

#[test]
fn a_module_compressed_here_is_code_of_its_own_length_at_either_quality() {
    // A module-like run of bytes that compresses well and one that does not.
    let plain: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
    let noisy: Vec<u8> = (0..5_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    for module in [&plain[..], &noisy[..], &[][..]] {
        let mut made = Vec::new();
        for quick in [0, 1] {
            let (mut code, mut len) = (std::ptr::null_mut(), usize::MAX);
            let answer = unsafe {
                psibase_code_compress(module.as_ptr(), module.len(), quick, &mut code, &mut len)
            };
            assert_eq!(answer, OK);
            let stream = unsafe { std::slice::from_raw_parts(code, len) }.to_vec();
            unsafe { psibase_code_free(code, len) };
            let (answer, back) = stored(&stream, module.len() as u32);
            assert_eq!(answer, OK);
            assert_eq!(back.as_deref(), Some(module));
            made.push(stream);
        }
        // The two qualities are the library's two functions.
        assert_eq!(made[0], psibase_code::compress_code(module));
        assert_eq!(made[1], psibase_code::compress_code_quick(module));
    }
    assert_ne!(
        psibase_code::compress_code(&plain),
        psibase_code::compress_code_quick(&plain),
        "the two qualities give different code for the same module"
    );
    // Giving back nothing does nothing.
    unsafe { psibase_code_free(std::ptr::null_mut(), 0) };
}

/// THE WINDOW A STREAM STATES IS FITTED TO THE MODULE, as its vector file
/// says (doc/consensus/vectors/code-window.json; the tools' choice, no rule
/// of the chain): the smallest of 2^16 and 2^18 to 2^24 that reaches back
/// the module's whole length, at every edge; never 2^17; the widest for
/// what none reaches. What this interface hands out, at either setting,
/// begins with the bits the file gives for that window, and inflates back
/// to the module.
/// (The faults: every module in the widest window, where the encoder asks
/// for 160 MiB whatever the module's size; a window counted as reaching
/// back 2^n bytes and not 2^n - 16; 2^17 among the windows.)
#[test]
fn the_window_a_stream_states_is_the_one_the_vector_file_gives() {
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../doc/consensus/vectors/code-window.json"
    ))
    .unwrap();
    let windows: Vec<u64> = file["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap())
        .collect();
    assert_eq!(windows, [16, 18, 19, 20, 21, 22, 23, 24]);
    let cases = file["cases"].as_array().unwrap();
    assert!(cases.len() >= 25, "{} cases", cases.len());
    let (mut published, mut quick, mut in_a_stream) = (0, 0, Vec::new());
    for case in cases {
        let number = |member: &str| case[member].as_u64().unwrap();
        let (len, bits) = (number("length") as usize, number("windowBits") as u8);
        let (header_bits, header) = (number("headerBits") as u32, number("header") as u8);
        assert_eq!(psibase_code::code_window_bits(len), bits, "{len} bytes");
        // How a stream states that window (RFC 7932, section 9.1).
        let states = if bits == 16 {
            (1, 0)
        } else {
            (4, 1 | (bits - 17) << 1)
        };
        assert_eq!((header_bits, header), states, "{len} bytes");
        // The streams. The published setting is the slow one in a test
        // build: at the edges of 2^16 and of 2^18. The quick one: up to a
        // module of 1 MiB, and the first case of 2^22 and of 2^23, so
        // that each window up to 2^23 is in a real stream. (2^24 is in
        // none here: the least module of it is 8 MiB.)
        let mut settings = Vec::new();
        if len <= 70_000 || (262_128..=262_129).contains(&len) {
            settings.push(0);
            published += 1;
        }
        if len <= 1_100_000 || len == 2_097_137 || len == 4_194_289 {
            settings.push(1);
            quick += 1;
            in_a_stream.push(bits);
        }
        if settings.is_empty() {
            continue;
        }
        // (a module-like run of bytes: it compresses, and not to nothing)
        let module: Vec<u8> = (0..len)
            .map(|i| ((i * 31) ^ (i / 97) ^ (i >> 11)) as u8)
            .collect();
        for setting in settings {
            let (mut code, mut code_len) = (std::ptr::null_mut(), usize::MAX);
            let answer = unsafe {
                psibase_code_compress(
                    module.as_ptr(),
                    module.len(),
                    setting,
                    &mut code,
                    &mut code_len,
                )
            };
            assert_eq!(answer, OK);
            let stream = unsafe { std::slice::from_raw_parts(code, code_len) }.to_vec();
            unsafe { psibase_code_free(code, code_len) };
            assert_eq!(
                stream[0] & ((1u8 << header_bits) - 1),
                header,
                "{len} bytes, setting {setting}"
            );
            let (answer, back) = stored(&stream, len as u32);
            assert_eq!(answer, OK, "{len} bytes, setting {setting}");
            assert_eq!(back.as_deref(), Some(&module[..]), "{len} bytes");
        }
    }
    assert!(published >= 7 && quick >= 19, "{published} and {quick}");
    in_a_stream.dedup();
    assert_eq!(in_a_stream, [16, 18, 19, 20, 21, 22, 23]);
    // (and past every case of the file)
    assert_eq!(psibase_code::code_window_bits(usize::MAX), 24);
}

#[test]
fn the_header_names_this_crates_numbers_and_functions() {
    let header = include_str!("../include/psibase_code.h");
    let number_of = |name: &str| -> i32 {
        let at = header
            .find(&format!("{name} = "))
            .unwrap_or_else(|| panic!("{name}"));
        let rest = &header[at + name.len() + 3..];
        let end = rest
            .find(|c: char| c != '-' && !c.is_ascii_digit())
            .unwrap();
        rest[..end].parse().unwrap()
    };
    assert_eq!(number_of("PSIBASE_CODE_OK"), OK);
    assert_eq!(number_of("PSIBASE_CODE_FAULT"), FAULT);
    for (name, why) in [
        ("PSIBASE_CODE_NOT_A_STREAM", NotCode::NotAStream),
        (
            "PSIBASE_CODE_BYTES_AFTER_THE_END",
            NotCode::BytesAfterTheEnd,
        ),
        ("PSIBASE_CODE_TOO_LARGE", NotCode::TooLarge),
        ("PSIBASE_CODE_OTHER_SIZE", NotCode::OtherSize),
        ("PSIBASE_CODE_ABOVE_THE_LIMIT", NotCode::AboveTheLimit),
    ] {
        assert_eq!(number_of(name), number(why), "{name}");
    }
    // Every function the header declares is one this crate exports, and
    // the other way round (the list is the crate's `#[no_mangle]` names).
    let source = include_str!("../src/lib.rs");
    let mut exported: Vec<&str> = source
        .split("#[no_mangle]")
        .skip(1)
        .map(|after| {
            let at = after.find("fn ").unwrap() + 3;
            &after[at..at + after[at..].find('(').unwrap()]
        })
        .collect();
    let mut declared: Vec<&str> = header
        .lines()
        .filter(|line| !line.starts_with(' ') && !line.starts_with("/*"))
        .filter_map(|line| {
            let open = line.find('(')?;
            let name = line[..open].rsplit([' ', '*']).next()?;
            name.starts_with("psibase_code_").then_some(name)
        })
        .collect();
    exported.sort();
    declared.sort();
    assert_eq!(exported, declared);
    assert_eq!(exported.len(), 6);
}
