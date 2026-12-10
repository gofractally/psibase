//! A measurement, not a part of the node: what a state delta
//! (doc/consensus/state-deltas.md) would look like partitioned by the
//! service that owns each key. Reads delta files with the node's own
//! reader; writes nothing.
//!
//! A partition: database 0 (`native`) as a whole; in every other database
//! the first 8 bytes of the key (the owning service's account number, big
//! endian). The canonical order (database, key) makes a partition one
//! contiguous run of bytes of the delta.
//!
//! ```sh
//! cargo run --offline --locked --release -p psinode-native --example delta_by_service_measure -- stats FILE...
//! ... -- blocks DIR [first last]        every block delta of DIR: totals and per-block distributions
//! ... -- groups FILE                    bytes by (database, service, table, index)
//! ... -- hash DIR first last count BASE timing of the two id schemes
//! ... -- fetch FILE                     fetch sizes under the per-partition scheme
//! ... -- accounts FILE SERVICE TABLE INDEX   rows whose key holds an account's number
//! ```

use psibase::{sha256, AccountNumber};
use psinode_native::state_delta::{self, Reader, Record};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn varlen(mut v: usize) -> usize {
    let mut n = 1;
    while v >= 0x80 {
        v >>= 7;
        n += 1;
    }
    n
}

#[derive(Default, Clone, Copy)]
struct Stat {
    bytes: u64,
    puts: u64,
    removes: u64,
    parts: u64,
    key_bytes: u64,
}
impl Stat {
    fn records(&self) -> u64 {
        self.puts + self.removes + self.parts
    }
    fn add(&mut self, o: &Stat) {
        self.bytes += o.bytes;
        self.puts += o.puts;
        self.removes += o.removes;
        self.parts += o.parts;
        self.key_bytes += o.key_bytes;
    }
}

/// (database, the first 8 bytes of the key; nothing for `native`).
type Partition = (u32, Vec<u8>);

fn partition_of(database: u32, key: &[u8]) -> Partition {
    if database == state_delta::NATIVE {
        (database, Vec::new())
    } else {
        (database, key[..key.len().min(8)].to_vec())
    }
}

fn db_name(db: u32) -> &'static str {
    match db {
        0 => "native",
        1 => "service",
        2 => "events0",
        3 => "events1",
        4 => "events2",
        5 => "events3",
        _ => "?",
    }
}

fn account_name(prefix: &[u8]) -> String {
    if prefix.len() != 8 {
        return format!("(short key {})", hex(prefix));
    }
    let value = u64::from_be_bytes(prefix.try_into().unwrap());
    let name = AccountNumber::new(value).to_string();
    if name.is_empty() {
        format!("0x{}", hex(prefix))
    } else {
        name
    }
}

fn part_name(p: &Partition) -> String {
    if p.0 == 0 {
        "native".to_string()
    } else {
        format!("{}/{}", db_name(p.0), account_name(&p.1))
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn native_table_name(t: u16) -> &'static str {
    match t {
        1 => "status",
        2 => "code",
        3 => "codeByHash",
        5 => "transactionWasmConfig",
        6 => "proofWasmConfig",
        7 => "config",
        8 => "notify",
        9 => "blockData",
        10 => "consensusChange",
        11 => "snapshot",
        12 => "scheduledSnapshot",
        13 => "logTruncate",
        20 => "usage",
        21 => "usageConfig",
        24 => "indexConfig",
        _ => "other",
    }
}

/// One record: its database, key, kind and the bytes it takes in the delta.
struct Row<'a> {
    database: u32,
    key: &'a [u8],
    kind: u8,
    size: usize,
}

/// Every row of a delta with its offset in the canonical bytes. A database
/// record's 5 bytes are counted before the first row of the database (they
/// are part of that row's partition's run, not of its `size`).
fn walk<'a>(bytes: &'a [u8], mut each: impl FnMut(usize, &Row<'a>)) -> (u32, u32) {
    let mut reader = Reader::new(bytes).unwrap_or_else(|e| panic!("not a delta: {e}"));
    let mut at = 13usize;
    let mut database = None;
    while let Some(record) = reader.next().unwrap_or_else(|e| panic!("not a delta: {e}")) {
        let row = match record {
            Record::Put { database, key, value } => {
                Row { database, key, kind: 2, size: 1 + varlen(key.len()) + key.len() + varlen(value.len()) + value.len() }
            }
            Record::Remove { database, key } => Row { database, key, kind: 3, size: 1 + varlen(key.len()) + key.len() },
            Record::Part { database, key, len, runs } => {
                Row { database, key, kind: 4, size: 1 + varlen(key.len()) + key.len() + varlen(len) + runs.len() }
            }
        };
        if database != Some(row.database) {
            database = Some(row.database);
            at += 5;
        }
        each(at, &row);
        at += row.size;
    }
    assert_eq!(at + 1, bytes.len(), "the sizes of the records do not add up to the file");
    (reader.first_block, reader.last_block)
}

fn note(stat: &mut Stat, row: &Row) {
    stat.bytes += row.size as u64;
    stat.key_bytes += row.key.len() as u64;
    match row.kind {
        2 => stat.puts += 1,
        3 => stat.removes += 1,
        _ => stat.parts += 1,
    }
}

#[derive(Default)]
struct Totals {
    partitions: BTreeMap<Partition, Stat>,
    native_tables: BTreeMap<u16, Stat>,
    /// `native` code rows (table 2) by the service whose code it is.
    code_rows: BTreeMap<Vec<u8>, Stat>,
    file_bytes: u64,
    files: u64,
}

fn native_table(key: &[u8]) -> u16 {
    if key.len() >= 2 {
        u16::from_be_bytes([key[0], key[1]])
    } else {
        0xffff
    }
}

impl Totals {
    fn row(&mut self, row: &Row) {
        note(self.partitions.entry(partition_of(row.database, row.key)).or_default(), row);
        if row.database == 0 {
            let table = native_table(row.key);
            note(self.native_tables.entry(table).or_default(), row);
            if table == 2 {
                note(self.code_rows.entry(row.key[3.min(row.key.len())..].to_vec()).or_default(), row);
            }
        }
    }

    fn print(&self, title: &str, top: usize) {
        println!("== {title}: {} file(s), {} bytes", self.files, self.file_bytes);
        let mut rows: Vec<(&Partition, &Stat)> = self.partitions.iter().collect();
        rows.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes));
        let total: u64 = rows.iter().map(|r| r.1.bytes).sum();
        let records: u64 = rows.iter().map(|r| r.1.records()).sum();
        println!("partitions {} ; record bytes {} ; records {}", rows.len(), total, records);
        for db in 0..=5u32 {
            let mut s = Stat::default();
            let mut n = 0;
            for (p, st) in &rows {
                if p.0 == db {
                    s.add(st);
                    n += 1;
                }
            }
            if n > 0 {
                println!(
                    "  database {} {}: partitions {} bytes {} ({:.2}%) records {} (put {} remove {} part {})",
                    db,
                    db_name(db),
                    n,
                    s.bytes,
                    100.0 * s.bytes as f64 / total.max(1) as f64,
                    s.records(),
                    s.puts,
                    s.removes,
                    s.parts
                );
            }
        }
        let mut cumulative = 0u64;
        let mut marks = [(0.5, 0usize), (0.9, 0), (0.99, 0), (0.999, 0)];
        println!("  rank | partition | bytes | share% | cumulative% | records | put | remove | part | mean record | mean key");
        for (i, (p, st)) in rows.iter().enumerate() {
            let before = cumulative;
            cumulative += st.bytes;
            for m in marks.iter_mut() {
                if (before as f64) < m.0 * total as f64 && cumulative as f64 >= m.0 * total as f64 {
                    m.1 = i + 1;
                }
            }
            if i < top {
                println!(
                    "  {} | {} | {} | {:.3} | {:.3} | {} | {} | {} | {} | {:.1} | {:.1}",
                    i + 1,
                    part_name(p),
                    st.bytes,
                    100.0 * st.bytes as f64 / total.max(1) as f64,
                    100.0 * cumulative as f64 / total.max(1) as f64,
                    st.records(),
                    st.puts,
                    st.removes,
                    st.parts,
                    st.bytes as f64 / st.records().max(1) as f64,
                    st.key_bytes as f64 / st.records().max(1) as f64
                );
            }
        }
        println!(
            "  partitions holding 50% / 90% / 99% / 99.9% of the bytes: {} / {} / {} / {}",
            marks[0].1, marks[1].1, marks[2].1, marks[3].1
        );
        let sizes: Vec<u64> = rows.iter().map(|r| r.1.bytes).collect();
        let under = |n: u64| sizes.iter().filter(|s| **s < n).count();
        println!(
            "  partitions under 64 B / 1 kB / 64 kB / 1 MiB: {} / {} / {} / {} ; median partition {} bytes",
            under(64),
            under(1024),
            under(65536),
            under(1 << 20),
            sizes.get(sizes.len() / 2).copied().unwrap_or(0)
        );
        println!("  native by table: table | bytes | records | put | remove | part");
        let mut tables: Vec<_> = self.native_tables.iter().collect();
        tables.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes));
        for (t, st) in tables {
            println!(
                "    {} {} | {} | {} | {} | {} | {}",
                t,
                native_table_name(*t),
                st.bytes,
                st.records(),
                st.puts,
                st.removes,
                st.parts
            );
        }
        let mut code: Vec<_> = self.code_rows.iter().collect();
        code.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes));
        println!("  native code rows: {} services; the largest:", code.len());
        for (k, st) in code.iter().take(8) {
            println!("    {} | {} | {}", account_name(k), st.bytes, st.records());
        }
    }
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn block_files(dir: &Path, first: u32, last: u32) -> Vec<(u32, PathBuf)> {
    let mut out = Vec::new();
    for file in std::fs::read_dir(dir).unwrap().flatten() {
        let name = file.file_name().to_string_lossy().to_string();
        if !name.ends_with(".delta") || name.len() < 8 {
            continue;
        }
        let Ok(number) = u32::from_str_radix(&name[..8], 16) else { continue };
        if number >= first && number <= last {
            out.push((number, file.path()));
        }
    }
    out.sort();
    out
}

fn quantile(sorted: &[u64], q: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

fn dist(name: &str, values: &mut Vec<u64>) {
    values.sort();
    let sum: u64 = values.iter().sum();
    println!(
        "  {name}: n {} min {} p10 {} median {} mean {:.1} p90 {} p99 {} max {}",
        values.len(),
        values.first().copied().unwrap_or(0),
        quantile(values, 0.1),
        quantile(values, 0.5),
        sum as f64 / values.len().max(1) as f64,
        quantile(values, 0.9),
        quantile(values, 0.99),
        values.last().copied().unwrap_or(0)
    );
}

fn stats(files: &[String]) {
    let mut all = Totals::default();
    for file in files {
        let bytes = read(Path::new(file));
        let mut one = Totals { files: 1, file_bytes: bytes.len() as u64, ..Default::default() };
        let (first, last) = walk(&bytes, |_, row| one.row(row));
        one.print(&format!("{first}-{last} {}", Path::new(file).file_name().unwrap().to_string_lossy()), 40);
        if files.len() > 1 {
            all.files += 1;
            all.file_bytes += bytes.len() as u64;
            walk(&bytes, |_, row| all.row(row));
        }
    }
    if files.len() > 1 {
        all.print("all of the files above (a key in two files is counted twice)", 40);
    }
}

fn blocks(dir: &Path, first: u32, last: u32) {
    let files = block_files(dir, first, last);
    let mut all = Totals::default();
    let mut touched = Vec::new();
    let mut touched_native_tables = Vec::new();
    let mut per_partition = Vec::new();
    let mut under64 = Vec::new();
    let mut under1k = Vec::new();
    let mut file_sizes = Vec::new();
    // In how many blocks each partition appears.
    let mut appears: BTreeMap<Partition, u64> = BTreeMap::new();
    for (_, path) in &files {
        let bytes = read(path);
        all.files += 1;
        all.file_bytes += bytes.len() as u64;
        file_sizes.push(bytes.len() as u64);
        let mut block: BTreeMap<Partition, u64> = BTreeMap::new();
        let mut tables: BTreeMap<u16, u64> = BTreeMap::new();
        walk(&bytes, |_, row| {
            all.row(row);
            *block.entry(partition_of(row.database, row.key)).or_default() += row.size as u64;
            if row.database == 0 {
                *tables.entry(native_table(row.key)).or_default() += row.size as u64;
            }
        });
        touched.push(block.len() as u64);
        touched_native_tables.push(tables.len() as u64);
        under64.push(block.values().filter(|b| **b < 64).count() as u64);
        under1k.push(block.values().filter(|b| **b < 1024).count() as u64);
        for (p, b) in block {
            per_partition.push(b);
            *appears.entry(p).or_default() += 1;
        }
    }
    all.print(&format!("block deltas {first}..{last} of {}", dir.display()), 40);
    println!("== per block delta, blocks {first}..{last}");
    dist("file bytes", &mut file_sizes);
    dist("partitions touched (native = 1)", &mut touched);
    dist("native tables touched", &mut touched_native_tables);
    dist("partitions under 64 bytes, per block", &mut under64);
    dist("partitions under 1024 bytes, per block", &mut under1k);
    let n = per_partition.len();
    let c64 = per_partition.iter().filter(|b| **b < 64).count();
    let c1k = per_partition.iter().filter(|b| **b < 1024).count();
    println!(
        "  (block, partition) pairs: {n}; under 64 bytes {c64} ({:.1}%); under 1024 bytes {c1k} ({:.1}%)",
        100.0 * c64 as f64 / n.max(1) as f64,
        100.0 * c1k as f64 / n.max(1) as f64
    );
    dist("bytes of one partition in one block", &mut per_partition);
    let mut app: Vec<_> = appears.into_iter().collect();
    app.sort_by(|a, b| b.1.cmp(&a.1));
    println!("  partitions by the number of blocks they are in (of {}):", files.len());
    for (p, n) in app.iter().take(30) {
        println!("    {} | {}", part_name(p), n);
    }
}

fn groups(file: &Path) {
    let bytes = read(file);
    // (database, service, table, index) -> stat, key length range, one key.
    type Group = (u32, Vec<u8>, Vec<u8>);
    let mut map: BTreeMap<Group, (Stat, usize, usize, Vec<u8>, u64)> = BTreeMap::new();
    walk(&bytes, |_, row| {
        let (service, rest) = if row.database == 0 {
            (Vec::new(), &row.key[..row.key.len().min(3)])
        } else {
            let s = row.key.len().min(8);
            (row.key[..s].to_vec(), &row.key[s..row.key.len().min(11)])
        };
        let e = map.entry((row.database, service, rest.to_vec())).or_insert((Stat::default(), usize::MAX, 0, row.key.to_vec(), 0));
        note(&mut e.0, row);
        e.1 = e.1.min(row.key.len());
        e.2 = e.2.max(row.key.len());
    });
    let total: u64 = map.values().map(|v| v.0.bytes).sum();
    let mut rows: Vec<_> = map.into_iter().collect();
    rows.sort_by(|a, b| b.1 .0.bytes.cmp(&a.1 .0.bytes));
    println!("== groups of {}: {} groups, {} record bytes", file.display(), rows.len(), total);
    println!("  partition | table,index | bytes | share% | records | put/remove/part | mean record | key len min-max | a key");
    for ((db, service, rest), (st, min, max, key, _)) in rows.iter().take(80) {
        println!(
            "  {} | {} | {} | {:.3} | {} | {}/{}/{} | {:.1} | {}-{} | {}",
            part_name(&(*db, service.clone())),
            hex(rest),
            st.bytes,
            100.0 * st.bytes as f64 / total as f64,
            st.records(),
            st.puts,
            st.removes,
            st.parts,
            st.bytes as f64 / st.records().max(1) as f64,
            min,
            max,
            hex(&key[..key.len().min(48)])
        );
    }
}

/// The partitions of a delta as runs of its bytes: (partition, from, to).
/// The header goes with the first, the end byte with the last.
fn runs_of(bytes: &[u8]) -> Vec<(Partition, usize, usize)> {
    let mut out: Vec<(Partition, usize, usize)> = Vec::new();
    let mut current: Option<Partition> = None;
    let mut database = None;
    walk(bytes, |at, row| {
        let p = partition_of(row.database, row.key);
        if current.as_ref() != Some(&p) {
            // The database record (5 bytes before the row) starts the run.
            let from = if database != Some(row.database) { at - 5 } else { at };
            if let Some(last) = out.last_mut() {
                last.2 = from;
            }
            out.push((p.clone(), if out.is_empty() { 0 } else { from }, 0));
            current = Some(p);
        }
        database = Some(row.database);
    });
    if let Some(last) = out.last_mut() {
        last.2 = bytes.len();
    }
    out
}

/// Scheme (a): what the node does today.
fn id_whole(bytes: &[u8]) -> (psibase::Checksum256, u64) {
    let chunks = state_delta::chunks_of(bytes);
    let n = chunks.len() as u64;
    let nodes = if n > 1 { 1 + (n > 1024) as u64 * n.div_ceil(1024) } else { 0 };
    (psibase::files_format::build_tree(&chunks).0.digest, n + nodes)
}

/// Scheme (b): each partition its own file (1 MiB chunks and the same
/// tree), a leaf hash of (database, service, partition id, size) for each,
/// and a binary tree of sha256(left ‖ right) over the leaves in order; an
/// odd node is carried up.
fn id_by_partition(bytes: &[u8], runs: &[(Partition, usize, usize)]) -> (psibase::Checksum256, u64) {
    let mut hashes = 0u64;
    let mut level: Vec<psibase::Checksum256> = Vec::with_capacity(runs.len());
    for (p, from, to) in runs {
        let (id, n) = id_whole(&bytes[*from..*to]);
        hashes += n + 1;
        let mut leaf = [0u8; 4 + 8 + 32 + 8];
        leaf[..4].copy_from_slice(&p.0.to_le_bytes());
        leaf[4..4 + p.1.len()].copy_from_slice(&p.1);
        leaf[12..44].copy_from_slice(id.as_ref());
        leaf[44..].copy_from_slice(&((to - from) as u64).to_le_bytes());
        level.push(sha256(&leaf));
    }
    if level.is_empty() {
        return (sha256(&[]), 1);
    }
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            if pair.len() == 2 {
                let mut both = [0u8; 64];
                both[..32].copy_from_slice(pair[0].as_ref());
                both[32..].copy_from_slice(pair[1].as_ref());
                next.push(sha256(&both));
                hashes += 1;
            } else {
                next.push(pair[0].clone());
            }
        }
        level = next;
    }
    (level[0].clone(), hashes)
}

fn load() -> String {
    let out = std::process::Command::new("sysctl").args(["-n", "vm.loadavg"]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn hash(dir: &Path, first: u32, last: u32, count: usize, base: Option<&Path>) {
    let files = block_files(dir, first, last);
    let step = (files.len() / count).max(1);
    let sample: Vec<Vec<u8>> = files.iter().step_by(step).take(count).map(|(_, p)| read(p)).collect();
    println!("== hash: {} block deltas of blocks {first}..{last} (every {step}th); load before: {}", sample.len(), load());
    let all_runs: Vec<_> = sample.iter().map(|b| runs_of(b)).collect();
    let mut a_ns = vec![u64::MAX; sample.len()];
    let mut b_ns = vec![u64::MAX; sample.len()];
    let mut walk_ns = vec![u64::MAX; sample.len()];
    let mut a_hashes = 0u64;
    let mut b_hashes = 0u64;
    let rounds = 9;
    let mut sink = 0u8;
    for round in 0..rounds {
        for (i, bytes) in sample.iter().enumerate() {
            let t = Instant::now();
            let (id, n) = id_whole(bytes);
            let d = t.elapsed().as_nanos() as u64;
            a_ns[i] = a_ns[i].min(d);
            sink ^= id.as_ref()[0];
            let t = Instant::now();
            let (id, m) = id_by_partition(bytes, &all_runs[i]);
            let d = t.elapsed().as_nanos() as u64;
            b_ns[i] = b_ns[i].min(d);
            sink ^= id.as_ref()[0];
            let t = Instant::now();
            let r = runs_of(bytes);
            let d = t.elapsed().as_nanos() as u64;
            walk_ns[i] = walk_ns[i].min(d);
            sink ^= r.len() as u8;
            if round == 0 {
                a_hashes += n;
                b_hashes += m;
            }
        }
    }
    let n = sample.len() as f64;
    let bytes: u64 = sample.iter().map(|b| b.len() as u64).sum();
    let parts: usize = all_runs.iter().map(|r| r.len()).sum();
    let sa: u64 = a_ns.iter().sum();
    let sb: u64 = b_ns.iter().sum();
    let sw: u64 = walk_ns.iter().sum();
    println!(
        "  sample: {} bytes, mean {:.0} bytes a delta, mean {:.1} partitions a delta (best of {rounds} rounds for each delta)",
        bytes,
        bytes as f64 / n,
        parts as f64 / n
    );
    println!(
        "  (a) whole: mean {:.0} ns a delta ({:.0} MB/s), {:.2} hashes a delta",
        sa as f64 / n,
        bytes as f64 / 1e6 / (sa as f64 / 1e9),
        a_hashes as f64 / n
    );
    println!(
        "  (b) by partition: mean {:.0} ns a delta ({:.0} MB/s), {:.2} hashes a delta; extra {:.0} ns ({:+.1}%), extra hashes {:.2} a delta",
        sb as f64 / n,
        bytes as f64 / 1e6 / (sb as f64 / 1e9),
        b_hashes as f64 / n,
        (sb as f64 - sa as f64) / n,
        100.0 * (sb as f64 - sa as f64) / sa as f64,
        (b_hashes - a_hashes) as f64 / n
    );
    println!("  reading the records to find the partitions (a writer knows them): mean {:.0} ns a delta", sw as f64 / n);
    dist("(a) ns", &mut a_ns.clone());
    dist("(b) ns", &mut b_ns.clone());
    println!("  load after: {} (sink {sink})", load());

    if let Some(base) = base {
        let bytes = read(base);
        let t = Instant::now();
        let runs = runs_of(&bytes);
        let walk_s = t.elapsed().as_secs_f64();
        println!("== hash: {} of {} bytes, {} partitions; reading its records {:.3} s; load before: {}", base.display(), bytes.len(), runs.len(), walk_s, load());
        let mut best_a = f64::MAX;
        let mut best_b = f64::MAX;
        let mut all_a = Vec::new();
        let mut all_b = Vec::new();
        let mut counts = (0, 0);
        for _ in 0..5 {
            let t = Instant::now();
            let (id, n) = id_whole(&bytes);
            let d = t.elapsed().as_secs_f64();
            best_a = best_a.min(d);
            all_a.push(format!("{d:.3}"));
            sink ^= id.as_ref()[0];
            let t = Instant::now();
            let (id, m) = id_by_partition(&bytes, &runs);
            let d = t.elapsed().as_secs_f64();
            best_b = best_b.min(d);
            all_b.push(format!("{d:.3}"));
            sink ^= id.as_ref()[0];
            counts = (n, m);
        }
        println!(
            "  (a) whole: best {:.3} s ({:.0} MB/s), runs {:?}, {} hashes",
            best_a,
            bytes.len() as f64 / 1e6 / best_a,
            all_a,
            counts.0
        );
        println!(
            "  (b) by partition: best {:.3} s ({:.0} MB/s), runs {:?}, {} hashes (extra {})",
            best_b,
            bytes.len() as f64 / 1e6 / best_b,
            all_b,
            counts.1,
            counts.1 as i64 - counts.0 as i64
        );
        println!("  load after: {} (sink {sink})", load());
    }
}

fn fetch(file: &Path) {
    let bytes = read(file);
    let mut runs = runs_of(&bytes);
    let n = runs.len();
    let depth = (n as f64).log2().ceil() as usize;
    println!("== fetch: {} of {} bytes; {} partitions; top tree: {} leaves x 32 = {} bytes; a path is {} hashes = {} bytes", file.display(), bytes.len(), n, n, n * 32, depth, depth * 32);
    runs.sort_by(|a, b| (b.2 - b.1).cmp(&(a.2 - a.1)));
    println!("  rank | partition | partition bytes | chunk list bytes (36 a chunk over 1 MiB) | path bytes | total | % of the whole");
    let line = |i: usize, r: &(Partition, usize, usize)| {
        let size = r.2 - r.1;
        let chunks = size.div_ceil(1 << 20);
        let list = if chunks > 1 { chunks * 36 } else { 0 };
        let total = size + list + depth * 32;
        println!(
            "  {} | {} | {} | {} | {} | {} | {:.4}",
            i + 1,
            part_name(&r.0),
            size,
            list,
            depth * 32,
            total,
            100.0 * total as f64 / bytes.len() as f64
        );
    };
    for (i, r) in runs.iter().enumerate().take(12) {
        line(i, r);
    }
    for q in [0.25, 0.5, 0.75, 0.9] {
        let i = ((n - 1) as f64 * q) as usize;
        line(i, &runs[i]);
    }
    line(n - 1, &runs[n - 1]);
}

#[derive(Default, Clone)]
struct Mul(u64);
impl std::hash::Hasher for Mul {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (v ^ (v >> 29)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
}
type Build = std::hash::BuildHasherDefault<Mul>;

/// The accounts: every u64 at byte 11 of a 19-byte key of the given group
/// (service, table, index). Then, for every row of databases other than
/// `native`, the accounts whose number is in the key after the service
/// (any byte offset): rows and bytes for each account.
fn accounts(file: &Path, service: &str, table: u16, index: u8) {
    let bytes = read(file);
    let service = service.parse::<AccountNumber>().unwrap().value.to_be_bytes();
    let mut prefix = service.to_vec();
    prefix.extend_from_slice(&table.to_be_bytes());
    prefix.push(index);
    // account -> (rows, bytes, rows in the largest group)
    let mut set: HashMap<u64, (u32, u64), Build> = HashMap::default();
    walk(&bytes, |_, row| {
        if row.database == 1 && row.key.len() == 19 && row.key.starts_with(&prefix) {
            set.insert(u64::from_be_bytes(row.key[11..19].try_into().unwrap()), (0, 0));
        }
    });
    println!("== accounts: {} accounts named by {} table {} index {} in {}", set.len(), hex(&service), table, index, file.display());
    type Group = (u32, Vec<u8>, Vec<u8>, usize);
    let mut by_group: BTreeMap<Group, (u64, u64)> = BTreeMap::new();
    let mut rows_total = 0u64;
    let mut rows_with = 0u64;
    let mut bytes_with = 0u64;
    let mut rows_with_two = 0u64;
    walk(&bytes, |_, row| {
        if row.database == 0 || row.key.len() < 19 {
            if row.database != 0 {
                rows_total += 1;
            }
            return;
        }
        rows_total += 1;
        let mut found = 0;
        let mut last = u64::MAX;
        for at in 11..=row.key.len() - 8 {
            let v = u64::from_be_bytes(row.key[at..at + 8].try_into().unwrap());
            if v == last {
                continue;
            }
            if let Some(e) = set.get_mut(&v) {
                e.0 += 1;
                e.1 += row.size as u64;
                found += 1;
                last = v;
                let g = by_group.entry((row.database, row.key[..8].to_vec(), row.key[8..11].to_vec(), at)).or_default();
                g.0 += 1;
                g.1 += row.size as u64;
            }
        }
        if found > 0 {
            rows_with += 1;
            bytes_with += row.size as u64;
        }
        if found > 1 {
            rows_with_two += 1;
        }
    });
    println!(
        "  rows outside native: {rows_total}; rows whose key holds an account: {rows_with} ({bytes_with} bytes); of them with two accounts or more: {rows_with_two}"
    );
    println!("  where: partition | table,index | offset of the account in the key | rows | bytes");
    let mut groups: Vec<_> = by_group.into_iter().collect();
    groups.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    for ((db, service, rest, at), (rows, bytes)) in groups.iter().take(40) {
        println!("    {} | {} | {} | {} | {}", part_name(&(*db, service.clone())), hex(rest), at, rows, bytes);
    }
    let mut rows: Vec<u64> = set.values().map(|v| v.0 as u64).collect();
    let mut sizes: Vec<u64> = set.values().map(|v| v.1).collect();
    dist("rows for one account", &mut rows);
    dist("bytes of those rows for one account", &mut sizes);
    let mut top: Vec<_> = set.iter().collect();
    top.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    println!("  the accounts with the most bytes:");
    for (a, (rows, bytes)) in top.iter().take(8) {
        println!("    {} | {} rows | {} bytes", AccountNumber::new(**a), rows, bytes);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, default: u32| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(default);
    match args.first().map(|s| s.as_str()) {
        Some("stats") => stats(&args[1..]),
        Some("blocks") => blocks(Path::new(&args[1]), number(2, 2), number(3, u32::MAX)),
        Some("groups") => groups(Path::new(&args[1])),
        Some("hash") => hash(Path::new(&args[1]), number(2, 2), number(3, u32::MAX), number(4, 500) as usize, args.get(5).map(Path::new)),
        Some("fetch") => fetch(Path::new(&args[1])),
        Some("accounts") => accounts(Path::new(&args[1]), &args[2], number(3, 0) as u16, number(4, 0) as u8),
        _ => eprintln!("usage: stats FILE... | blocks DIR [first last] | groups FILE | hash DIR first last count [BASE] | fetch FILE | accounts FILE SERVICE TABLE INDEX"),
    }
}
