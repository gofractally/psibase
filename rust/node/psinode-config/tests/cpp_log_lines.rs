//! The log formats and filters against a C++ node's own output.
//!
//! `capture/log_capture.py` ran the reference `psinode` (0.29.0) with one
//! file logger for each format and each filter in `fixtures/log/meta.json`.
//! Every record in those files starts with a probe: every attribute of the
//! record, each with a presence mark and its length-prefixed text, and the
//! record as JSON. The tests rebuild the record from the probe, and
//!
//! * format it with the format of the file and compare with what the C++
//!   wrote, byte for byte;
//! * apply each filter to the records of the unfiltered file and compare
//!   with the records the C++ let through.
//!
//! The stored files are a sample of one capture (the same records in every
//! file). With `PSINODE_LOG_CAPTURE` naming the directory of a full capture
//! the tests run over that as well; under `PSINODE_REQUIRE=1` (CI) they fail
//! without it.

use psibase::AccountNumber;
use psinode_config::log::filter::Filter;
use psinode_config::log::format::Format;
use psinode_config::log::{Kind, Level, Record, TimeStamp, Value, ATTRIBUTES};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn roots() -> Vec<PathBuf> {
    let mut roots = vec![Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("log")];
    match std::env::var_os("PSINODE_LOG_CAPTURE").map(PathBuf::from) {
        Some(dir) if dir.join("meta.json").exists() => roots.push(dir),
        // In CI the full capture of this build's C++ node is required.
        other if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") => panic!(
            "PSINODE_REQUIRE=1: PSINODE_LOG_CAPTURE must name the output directory of capture/log_capture.py (it is {other:?})"
        ),
        Some(dir) => roots.push(dir),
        None => {}
    }
    roots
}

fn read(root: &Path, name: &str) -> Vec<u8> {
    let plain = root.join(name);
    if plain.exists() {
        return std::fs::read(plain).unwrap();
    }
    let mut out = Vec::new();
    // A logger that took no record made no file.
    if !root.join(format!("{name}.gz")).exists() {
        return out;
    }
    flate2::read::GzDecoder::new(std::fs::File::open(root.join(format!("{name}.gz"))).unwrap())
        .read_to_end(&mut out)
        .unwrap();
    out
}

fn meta(root: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(root.join("meta.json")).unwrap()).unwrap()
}

/// One FrameDec frame at `pos`: its payload, and the position after it
fn read_frame(data: &[u8], pos: usize) -> (&[u8], usize) {
    let space = pos + data[pos..].iter().position(|&c| c == b' ').unwrap();
    let length: usize = std::str::from_utf8(&data[pos..space])
        .unwrap()
        .parse()
        .unwrap();
    (&data[space + 1..space + 1 + length], space + 1 + length)
}

/// The probe of a record, and the output of the format under test if the
/// file has one
type Captured<'a> = (&'a [u8], Option<&'a [u8]>);

/// The records of a log file
fn records(data: &[u8]) -> Vec<Captured<'_>> {
    let mut result = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        let (probe, next) = read_frame(data, pos);
        pos = next;
        let mut output = None;
        let last;
        if data.get(pos) != Some(&b'\n') {
            let (out, next) = read_frame(data, pos);
            pos = next;
            output = Some(out);
            last = out.last().copied();
        } else {
            last = probe.last().copied();
        }
        // The sink ends a record with a line break unless it has one.
        if last != Some(b'\n') {
            assert_eq!(data.get(pos), Some(&b'\n'));
            pos += 1;
        }
        result.push((probe, output));
    }
    result
}

fn unhex32(text: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, pair) in text.chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    }
    out
}

/// The record a probe describes
fn rebuild(probe: &[u8]) -> Record {
    let mut record = Record::empty();
    let mut pos = 0;
    let mut texts: BTreeMap<&str, &[u8]> = BTreeMap::new();
    for (name, _) in ATTRIBUTES {
        let present = probe[pos] == b'1';
        let (text, next) = read_frame(probe, pos + 1);
        pos = next;
        if present {
            texts.insert(name, text);
        }
    }
    let (_console, next) = read_frame(probe, pos);
    let (json, next) = read_frame(probe, next);
    assert_eq!(next, probe.len());
    // The probe has the message as `{Message}` prints it, with control
    // characters replaced; the JSON has it as it was.
    let json: serde_json::Value = serde_json::from_slice(json).unwrap();
    for (name, kind) in ATTRIBUTES {
        let Some(text) = texts.get(name) else {
            continue;
        };
        let s = std::str::from_utf8(text).unwrap_or("");
        let value = match kind {
            Kind::Str if name == "Message" => {
                Value::Str(json["Message"].as_str().unwrap().as_bytes().to_vec())
            }
            Kind::Str => Value::Str(text.to_vec()),
            Kind::Level => Value::Level(Level::from_name(s).unwrap()),
            Kind::Time => {
                // YYYY-MM-DDThh:mm:ss.mmmZ
                let (seconds, _) = TimeStamp::parse(format!("{}Z", &s[..19]).as_bytes()).unwrap();
                let millis: i64 = s[20..23].parse().unwrap();
                Value::Time(TimeStamp(seconds.0 + millis * 1000))
            }
            Kind::Hash => Value::Hash(unhex32(text).into()),
            Kind::Account => Value::Account(AccountNumber::from_exact(s).unwrap()),
            Kind::Int => Value::Int(s.parse().unwrap()),
            Kind::Unsigned => Value::Unsigned(s.parse().unwrap()),
            Kind::U64 => Value::U64(s.parse().unwrap()),
            Kind::Micros => Value::Micros(s.parse().unwrap()),
            Kind::ProcessId => Value::ProcessId(s.parse().unwrap()),
            Kind::BlockHeader => Value::BlockHeader(Arc::new(
                psio::json::decode::<psio::json::IJson, psibase::BlockHeader>(s).unwrap(),
            )),
            Kind::Trace => Value::Trace(Arc::new(
                psio::json::decode::<psio::json::IJson, psibase::TransactionTrace>(s).unwrap(),
            )),
        };
        record.set(name, value);
    }
    record
}

extern "C" {
    fn tzset();
}

/// The BSD syslog header has the local time: the capture's time zone
fn set_time_zone(meta: &serde_json::Value) {
    std::env::set_var("TZ", meta["tz"].as_str().unwrap());
    // SAFETY: tzset reads the environment; the tests of this file that
    // format times all call this first with the same value.
    unsafe { tzset() };
}

/// The format a logger of the capture had: the probe and the format under
/// test, each in a frame (`log_capture.py`, `node_config`).
fn logger_format(meta: &serde_json::Value, format: Option<&str>) -> Format {
    let probe = meta["probe"].as_str().unwrap();
    let text = match format {
        Some(format) => format!("{{FrameDec:{probe}}}{{FrameDec:{format}}}"),
        None => format!("{{FrameDec:{probe}}}"),
    };
    Format::parse(&text).unwrap()
}

/// The text a sink wrote for a record: its frames, without the line break
/// the sink adds
fn written<'a>(data: &'a [u8], probe: &'a [u8], output: Option<&'a [u8]>) -> &'a [u8] {
    let start = probe.as_ptr() as usize - data.as_ptr() as usize;
    let end = match output {
        Some(out) => out.as_ptr() as usize - data.as_ptr() as usize + out.len(),
        None => start + probe.len(),
    };
    // back over "<len> "
    let mut begin = start - 1;
    while begin > 0 && data[begin - 1].is_ascii_digit() {
        begin -= 1;
    }
    &data[begin..end]
}

#[test]
// Waits for the node program written in C++ to name a claim's code by its whole hash, and
// for `capture/log_capture.py` to be run on it again: the stored records hold each block
// header as that program wrote it, with no `merkleRoot`, and a claim's first member `service` (gofractally/psibase#3275).
// Take this mark out in the commit that lands that capture: a pass is red.
#[should_panic(expected = r#"missing required member \"merkleRoot\" of BlockHeader"#)]
fn every_format_gives_the_line_the_cpp_node_wrote() {
    // The attributes some record of some capture has.
    let mut seen: std::collections::BTreeSet<&str> = Default::default();
    for root in roots() {
        let meta = meta(&root);
        set_time_zone(&meta);
        let mut total = 0;
        for (name, format_text) in meta["formats"].as_object().unwrap() {
            // The format as the node had it, probe and all: the probe's own
            // output (every attribute on its own) is compared too. A format
            // inside {FrameDec:...} is "inside an expansion", where `}}` is
            // not an escape; so the format under test is formatted nested,
            // as it was.
            let format = logger_format(&meta, Some(format_text.as_str().unwrap()));
            let data = read(&root, &format!("fmt-{name}.log"));
            let mut count = 0;
            let mut with: BTreeMap<&str, usize> = BTreeMap::new();
            for (probe, output) in records(&data) {
                let record = rebuild(probe);
                let ours = format.format(&record);
                let theirs = written(&data, probe, output);
                assert!(
                    ours == theirs,
                    "{}: format {name}\n  record: {record:?}\n  C++:  {:?}\n  Rust: {:?}",
                    root.display(),
                    String::from_utf8_lossy(theirs),
                    String::from_utf8_lossy(&ours)
                );
                count += 1;
                for (attribute, _) in ATTRIBUTES {
                    if record.has(attribute) {
                        *with.entry(attribute).or_default() += 1;
                    }
                }
            }
            println!(
                "{}: format {name}: {count} records identical",
                root.display()
            );
            assert!(count >= 50, "format {name}: {count} records");
            if name == "default" {
                println!("  records with each attribute: {with:?}");
                // Every attribute is in some record of the stored sample;
                // a full capture is of one run of one node, which need not
                // have logged every kind of record (a node that logs no
                // line for each transaction has no TransactionId).
                let absent: Vec<&str> = ATTRIBUTES
                    .iter()
                    .map(|(attribute, _)| *attribute)
                    .filter(|attribute| !with.contains_key(attribute))
                    .collect();
                if !absent.is_empty() {
                    println!("  no record of this capture has: {absent:?}");
                }
                seen.extend(with.keys().copied());
            }
            total += count;
        }
        println!(
            "{}: {total} lines identical in {} formats",
            root.display(),
            meta["formats"].as_object().unwrap().len()
        );
    }
    for (attribute, _) in ATTRIBUTES {
        assert!(seen.contains(attribute), "no record has {attribute}");
    }
}

fn multiset<'a>(probes: impl IntoIterator<Item = &'a [u8]>) -> BTreeMap<&'a [u8], usize> {
    let mut result = BTreeMap::new();
    for probe in probes {
        *result.entry(probe).or_default() += 1;
    }
    result
}

#[test]
// Waits for the node program written in C++ to name a claim's code by its whole hash, and
// for `capture/log_capture.py` to be run on it again: the stored records hold each block
// header as that program wrote it, a claim's first member `service` (gofractally/psibase#3275).
// Take this mark out in the commit that lands that capture: a pass is red.
#[should_panic(expected = r#"missing required member \"verifier\" of Claim"#)]
fn every_filter_passes_the_records_the_cpp_node_passed() {
    for root in roots() {
        let meta = meta(&root);
        set_time_zone(&meta);
        let all_data = read(&root, "flt-all.log");
        let all = multiset(records(&all_data).into_iter().map(|(probe, _)| probe));
        // A node that is shutting down may give its last record to some
        // loggers and not to others (seen: one "Connection closed" in 1,168
        // records). The records every logger without a filter has are the
        // ones the filters are compared on.
        let mut complete = all.clone();
        let format_data: Vec<Vec<u8>> = meta["formats"]
            .as_object()
            .unwrap()
            .keys()
            .map(|name| read(&root, &format!("fmt-{name}.log")))
            .collect();
        for data in &format_data {
            let there = multiset(records(data).into_iter().map(|(probe, _)| probe));
            for (probe, count) in complete.iter_mut() {
                *count = (*count).min(there.get(probe).copied().unwrap_or(0));
            }
        }
        complete.retain(|_, count| *count > 0);
        let total: usize = all.values().sum();
        let incomplete = total - complete.values().sum::<usize>();
        assert!(
            total >= 100 && incomplete <= 3,
            "{total} records, {incomplete} not in every file"
        );
        let rebuilt: Vec<(&[u8], usize, Record)> = complete
            .iter()
            .map(|(probe, count)| (*probe, *count, rebuild(probe)))
            .collect();
        for (name, filter_text) in meta["filters"].as_object().unwrap() {
            let Some(filter_text) = filter_text.as_str() else {
                continue;
            };
            let filter = Filter::parse(filter_text).unwrap();
            // Two threads may reach two loggers in different orders: the
            // records are compared as a multiset.
            let ours: BTreeMap<&[u8], usize> = rebuilt
                .iter()
                .filter(|(_, _, record)| filter.passes(record))
                .map(|(probe, count, _)| (*probe, *count))
                .collect();
            let data = read(&root, &format!("flt-{name}.log"));
            let mut theirs = multiset(records(&data).into_iter().map(|(probe, _)| probe));
            for (probe, count) in theirs.iter_mut() {
                *count = (*count).min(complete.get(probe).copied().unwrap_or(0));
            }
            theirs.retain(|_, count| *count > 0);
            let (n_ours, n_theirs) = (ours.values().sum::<usize>(), theirs.values().sum::<usize>());
            assert!(
                ours == theirs,
                "{}: filter {name} ({filter_text}): the C++ passed {n_theirs} records, Rust {n_ours}",
                root.display(),
            );
            println!(
                "{}: filter {name} ({filter_text}): {n_ours} of {} records, the same ones",
                root.display(),
                total - incomplete
            );
        }
        println!(
            "{}: {incomplete} of {total} records were not given to every logger",
            root.display()
        );
    }
}
