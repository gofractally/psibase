//! Test-only counters at the service boundary. Never retain row, action,
//! signature or answer contents. These numbers are not part of consensus or
//! the scenario digest. Row IO includes work rolled back by a refusal.
use super::*;
use serde::Serialize;

#[derive(Clone, Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    pub gets: u64,
    pub scans: u64,
    pub rows_read: u64,
    pub rows_written: u64,
    pub write_bytes: u64,
    pub rewrites: u64,
    pub identical_writes: u64,
    pub equal_offset_bytes: u64,
    pub rows_removed: u64,
}

impl Rows {
    pub fn write(&mut self, old: Option<&Vec<u8>>, new: &[u8]) {
        self.rows_written += 1;
        self.write_bytes += new.len() as u64;
        if let Some(old) = old {
            self.rewrites += 1;
            if old == new {
                self.identical_writes += 1;
                self.equal_offset_bytes += new.len() as u64;
                return;
            }
            // Positional byte equality only. A shifted string is not a
            // field match, and this is not a compression estimate.
            self.equal_offset_bytes += old.iter().zip(new).filter(|(a, b)| a == b).count() as u64;
        }
    }
    pub fn add(&mut self, x: &Self) {
        self.gets += x.gets;
        self.scans += x.scans;
        self.rows_read += x.rows_read;
        self.rows_written += x.rows_written;
        self.write_bytes += x.write_bytes;
        self.rewrites += x.rewrites;
        self.identical_writes += x.identical_writes;
        self.equal_offset_bytes += x.equal_offset_bytes;
        self.rows_removed += x.rows_removed;
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meter {
    pub rows: BTreeMap<String, Rows>,
    pub transaction_bytes: usize,
    pub proof_bytes: usize,
    pub actions: Vec<(String, usize)>,
    pub queries: Vec<(String, usize, usize)>,
    pub ui_events: BTreeMap<String, (usize, usize)>,
    pub history_events: BTreeMap<String, (usize, usize)>,
}
impl Meter {
    pub fn transaction(&mut self, tx: &Transaction, proofs: &[Vec<u8>], packed_size: usize) {
        self.transaction_bytes = packed_size;
        self.proof_bytes = proofs.iter().map(Vec::len).sum();
        self.actions = tx
            .actions
            .iter()
            .map(|a| (format!("{}.{}", a.service, a.method), a.rawData.len()))
            .collect();
    }

    pub fn rpc(&mut self, a: &Action, result: &[u8]) {
        if a.method != psibase::MethodNumber::from_name("serveSys") {
            return;
        }
        let Ok(args) = psio::from_pssz::<psibase::server_interface::server_action_structs::serveSys>(
            &a.rawData,
        ) else {
            return;
        };
        let Ok(Some(reply)) = psio::from_pssz::<Option<psibase::HttpReply>>(result) else {
            return;
        };
        // Do not include host names, query strings or variables.
        let path = match args.request.target.to_string_lossy().as_ref() {
            "/pql" => "pql",
            "/pql-schema" => "schema",
            "/graphql" => "graphql",
            _ => "http",
        };
        self.queries.push((
            format!("{} {path}", a.service),
            args.request.body.len(),
            reply.body.len(),
        ));
    }

    pub fn events(&mut self, events: &[(u64, u32, Vec<u8>)]) {
        for (id, kind, bytes) in events {
            // Use the same portion delivered by the subscription broker.
            let Some(header) = bytes.get(4..6) else {
                continue;
            };
            let start = 2 + u16::from_le_bytes([header[0], header[1]]) as usize;
            let table = if *kind == 0 {
                &mut self.ui_events
            } else {
                &mut self.history_events
            };
            let entry = table.entry(Account::new(*id).to_string()).or_default();
            entry.0 += 1;
            entry.1 += bytes.len().saturating_sub(start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positional_matches_and_identical_puts_are_distinct() {
        let mut rows = Rows::default();
        rows.write(None, &[1, 2, 3]);
        rows.write(Some(&vec![1, 2, 3]), &[1, 7, 3]);
        rows.write(Some(&vec![1, 7, 3]), &[1, 7, 3]);
        assert_eq!(
            (rows.rows_written, rows.rewrites, rows.write_bytes),
            (3, 2, 9)
        );
        assert_eq!((rows.equal_offset_bytes, rows.identical_writes), (5, 1));
    }
}
