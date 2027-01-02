//! What can be proven of an account's code: one leaf of the state tree.
use crate::{AccountNumber, Checksum256 as Hash, CodeEntriesRow, CodeRow, SITE_KIND};

/// What the state tree commits to for one account's code
/// (gofractally/psibase#3374, doc/consensus/provable-state.md): the leaf
/// of kind [`Code`](psibase_provable::Kind::Code), the account and an empty
/// key has [`Leaf::row`] as its value.
///
/// It is made of two rows of the `native` database and nothing else: the
/// account's code row and its row of code entries (table 34). An account
/// with no code hash and no row of code entries has no leaf.
///
/// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT, and has no leaf: the
/// numbers 0 to 255 ([`AccountNumber::base`] is the primary: the number
/// with its lowest 8 bits made zero). No name's spelling is one of them;
/// 1 to 255 have a text all the same, the sub-numbers of the null primary
/// (`#aaaaaaaaaaaaa+1` to `#aaaaaaaaaaaaa+255`). A node refuses a code row
/// and a row of code entries of such a number where a block or a state
/// delta writes either, so neither leaves one; a snapshot's rows are held
/// only by the signed hash of the whole state. [`Leaf::of_rows`] gives
/// such a number no leaf whatever rows it is handed, and bytes under the
/// leaf's key of one are no leaf's row ([`Leaf::of_row`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    pub account: u64,
    /// The hash of the entry of kind [`SITE_KIND`]; zero where the account
    /// has none.
    pub site: Hash,
    /// The code row's hash; zero where the account has no code row, or one
    /// with no hash.
    pub code: Hash,
    /// The code row's vm type and vm version; zero where `code` is.
    pub vm: [u8; 2],
    /// The entries of the other kinds (2 to 255), in rising order of kind.
    pub further: Vec<(u8, Hash)>,
}

impl Leaf {
    /// The leaf of the account with this code row and this row of code
    /// entries (each `None` where the account has none), or `None` where
    /// the account has no leaf: it has no code hash and no entry, or its
    /// primary is 0 and it is no account. The row of code entries is one
    /// the check of its form admits ([`CodeEntriesRow::canonical`]).
    pub fn of_rows(
        account: AccountNumber,
        code: Option<&CodeRow>,
        entries: Option<&CodeEntriesRow>,
    ) -> Option<Leaf> {
        if account.base().value == 0 {
            return None;
        }
        let mut leaf = Leaf {
            account: account.value,
            site: [0; 32].into(),
            code: [0; 32].into(),
            vm: [0; 2],
            further: Vec::new(),
        };
        if let Some(row) = code.filter(|row| row.codeHash != [0; 32]) {
            leaf.code = row.codeHash;
            leaf.vm = [row.vmType, row.vmVersion];
        }
        for entry in entries.iter().flat_map(|row| &row.entries) {
            if entry.kind == SITE_KIND {
                leaf.site = entry.hash;
            } else {
                leaf.further.push((entry.kind, entry.hash));
            }
        }
        (!leaf.absent()).then_some(leaf)
    }

    /// Nothing is in it: such an account has no leaf.
    fn absent(&self) -> bool {
        self.site == [0; 32] && self.code == [0; 32] && self.further.is_empty()
    }

    /// The leaf's value: the site hash, the code hash, the vm
    /// type and version (66 bytes: what the row is while the account has
    /// no entry of a further kind), then each further entry as its kind
    /// and its hash (33 bytes each).
    pub fn row(&self) -> Vec<u8> {
        let mut row = Vec::with_capacity(66 + 33 * self.further.len());
        row.extend_from_slice(&self.site[..]);
        row.extend_from_slice(&self.code[..]);
        row.extend_from_slice(&self.vm);
        for (kind, hash) in &self.further {
            row.push(*kind);
            row.extend_from_slice(&hash[..]);
        }
        row
    }

    /// The leaf that `row` is under the key of `account`, or why the bytes
    /// are not the row of a leaf: the one form [`Leaf::row`] writes, under
    /// the key of a number that is an account.
    pub fn of_row(account: u64, row: &[u8]) -> Result<Leaf, &'static str> {
        if row.len() < 66 || (row.len() - 66) % 33 != 0 {
            return Err("invalid deployment leaf length");
        }
        if AccountNumber::new(account).base().value == 0 {
            return Err("deployment leaf of no account");
        }
        let leaf = Leaf {
            account,
            site: row[..32].try_into().unwrap(),
            code: row[32..64].try_into().unwrap(),
            vm: row[64..66].try_into().unwrap(),
            further: row[66..]
                .chunks_exact(33)
                .map(|entry| (entry[0], entry[1..].try_into().unwrap()))
                .collect(),
        };
        if leaf.absent() {
            return Err("empty deployment leaf");
        }
        if leaf.code == [0; 32] && leaf.vm != [0; 2] {
            return Err("deployment leaf has a vm and no code");
        }
        let mut before = SITE_KIND;
        for (kind, hash) in &leaf.further {
            if *kind <= before {
                return Err("deployment leaf's further kinds do not rise from 2");
            }
            if *hash == [0; 32] {
                return Err("deployment leaf has a further entry with no hash");
            }
            before = *kind;
        }
        Ok(leaf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_provable::{path, value_hash, Kind};
    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The leaves of doc/consensus/vectors/deployment-tree.json: the leaf
    /// made of each case's rows has the file's row and the file's hash,
    /// reads back from its row, and an account the file gives no leaf has
    /// none: one without a code hash and without entries, and a number
    /// whose primary is 0 whatever its rows.
    #[test]
    fn a_leaf_is_as_the_vectors_say() {
        let file: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../doc/consensus/vectors/deployment-tree.json"
        )))
        .unwrap();
        let cases = file["leaves"].as_array().unwrap();
        let (mut plain, mut extended, mut none) = (0, 0, 0);
        let mut no_account = Vec::new();
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let account =
                AccountNumber::new(case["account"].as_str().unwrap().parse::<u64>().unwrap());
            let code = case["codeRow"].as_object().map(|row| CodeRow {
                codeNum: account,
                flags: 0,
                codeHash: unhex(row["codeHash"].as_str().unwrap()).try_into().unwrap(),
                vmType: row["vmType"].as_u64().unwrap() as u8,
                vmVersion: row["vmVersion"].as_u64().unwrap() as u8,
            });
            let entries: Vec<crate::CodeEntry> = case["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| crate::CodeEntry {
                    kind: entry["kind"].as_u64().unwrap() as u8,
                    hash: unhex(entry["hash"].as_str().unwrap()).try_into().unwrap(),
                })
                .collect();
            let entries = (!entries.is_empty()).then(|| CodeEntriesRow { account, entries });
            // (a row of entries the vectors give is one the check admits)
            if let Some(row) = &entries {
                let key = psio::to_key(&crate::code_entries_key(account));
                assert_eq!(
                    CodeEntriesRow::canonical(&key, &psio::to_pssz(row)).as_ref(),
                    Ok(row),
                    "{name}"
                );
            }
            let leaf = Leaf::of_rows(account, code.as_ref(), entries.as_ref());
            assert_eq!(leaf.is_some(), case["hasLeaf"].as_bool().unwrap(), "{name}");
            let Some(leaf) = leaf else {
                none += 1;
                if account.base().value == 0 {
                    // (it has a code row with a hash: it is the number
                    // that leaves it no leaf)
                    assert!(code.is_some_and(|row| row.codeHash != [0; 32]), "{name}");
                    no_account.push(account.value);
                }
                continue;
            };
            let row = unhex(case["row"].as_str().unwrap());
            assert_eq!(leaf.row(), row, "{name}");
            let path = path(Kind::Code, account.value, &[]);
            assert_eq!(
                path.to_vec(),
                unhex(case["path"].as_str().unwrap()),
                "{name}"
            );
            assert_eq!(
                value_hash(&row).to_vec(),
                unhex(case["valueHash"].as_str().unwrap()),
                "{name}"
            );
            assert_eq!(
                Leaf::of_row(account.value, &row).as_ref(),
                Ok(&leaf),
                "{name}"
            );
            assert_eq!(row.len(), 66 + 33 * leaf.further.len(), "{name}");
            if leaf.further.is_empty() {
                plain += 1;
            } else {
                extended += 1;
            }
        }
        assert_eq!((plain, extended, none), (9, 4, 5));
        assert_eq!(no_account, [0, 1, 255]);
    }

    /// The bytes that are not the row of a leaf: each one rule away from a
    /// row that is.
    #[test]
    fn a_row_of_another_form_is_not_a_leaf() {
        const ALICE: u64 = 0x700;
        let leaf = Leaf {
            account: ALICE,
            site: [1; 32].into(),
            code: [2; 32].into(),
            vm: [0, 1],
            further: vec![(2, [3; 32].into()), (7, [4; 32].into())],
        };
        let row = leaf.row();
        assert_eq!(row.len(), 132);
        assert_eq!(Leaf::of_row(ALICE, &row), Ok(leaf.clone()));
        let refused = |account: u64, row: &[u8], why: &str| {
            assert_eq!(Leaf::of_row(account, row), Err(why), "{row:02x?}");
        };
        // A number whose primary is 0 is no account: under its key there
        // is no leaf's row. 256 is the first number that is one.
        for number in [0, 1, 255] {
            refused(number, &row, "deployment leaf of no account");
        }
        assert_eq!(
            Leaf::of_row(256, &row),
            Ok(Leaf {
                account: 256,
                ..leaf.clone()
            })
        );
        for len in [0, 65, 67, 98, 131, 133] {
            let mut other = row.clone();
            other.resize(len, 9);
            refused(ALICE, &other, "invalid deployment leaf length");
        }
        refused(ALICE, &[0; 66], "empty deployment leaf");
        // a vm with no code
        let mut other = row.clone();
        other[32..64].fill(0);
        refused(ALICE, &other, "deployment leaf has a vm and no code");
        // kinds 0 and 1 are not further kinds; kinds rise strictly
        let rising = "deployment leaf's further kinds do not rise from 2";
        for (at, kind) in [(66, 0), (66, 1), (99, 2), (99, 1)] {
            let mut other = row.clone();
            other[at] = kind;
            refused(ALICE, &other, rising);
        }
        let mut other = row.clone();
        other[100..132].fill(0);
        refused(
            ALICE,
            &other,
            "deployment leaf has a further entry with no hash",
        );
        // a further entry alone is a leaf
        let alone = Leaf {
            site: [0; 32].into(),
            code: [0; 32].into(),
            vm: [0; 2],
            further: vec![(255, [5; 32].into())],
            ..leaf
        };
        assert_eq!(Leaf::of_row(ALICE, &alone.row()), Ok(alone.clone()));
    }
}
