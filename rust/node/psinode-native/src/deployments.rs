//! The leaf of an account's code in the state tree
//! (doc/consensus/provable-state.md; `state_tree.rs` has the tree).
//!
//! An account has a leaf while it has a code row with a hash or a row of
//! code entries (native table 34). It is made of those two rows and of
//! nothing else: no table of any service is read here. Its path is of kind
//! 0, which no service can write.
use crate::{
    db::Database,
    error::{Error, Result},
};
use psibase::{deployments::Leaf, AccountNumber, CodeEntriesRow, CodeRow, DbId};
use psibase_provable::{path, value_hash, Kind};

/// The account whose leaf a write of the row under `key` can change: the
/// account of a code row or of a row of code entries. No other write is a
/// reason to make a leaf again.
pub(crate) fn candidate(db: DbId, key: &[u8]) -> Option<u64> {
    let of = |table: psibase::NativeTable| key[..2] == table.to_be_bytes();
    (db == DbId::Native
        && key.len() == 11
        && key[2] == psibase::NATIVE_TABLE_PRIMARY_INDEX
        && (of(psibase::CODE_TABLE) || of(psibase::CODE_ENTRY_TABLE)))
    .then(|| u64::from_be_bytes(key[3..].try_into().unwrap()))
}

/// The leaf the rows of a state give an account: of its code row and its
/// row of code entries, two reads of the `native` database. Each row was
/// held to its form where a block wrote it (a service's put, the first
/// block) and where a state delta brought it. A snapshot's rows are NOT
/// held to their form one by one: the hash of the whole state, which the
/// producers signed, stands for them (gofractally/psibase#3379). So a row
/// here that is not of its form is damage to this node's state, or came
/// in a snapshot the producers signed: either way it is not something the
/// block did.
fn leaf_of_rows(db: &Database, account: u64) -> Result<Option<Leaf>> {
    let id = AccountNumber::new(account);
    let read = |key: &[u8]| db.kv_get_raw(DbId::Native, key);
    let code = read(&psio::to_key(&psibase::code_key(id)))?
        .map(|bytes| {
            psio::from_pssz::<CodeRow>(&bytes).map_err(|e| {
                Error::msg(format!("the code row of account {id} does not decode: {e}"))
            })
        })
        .transpose()?;
    let key = psio::to_key(&psibase::code_entries_key(id));
    let entries = read(&key)?
        .map(|bytes| {
            CodeEntriesRow::canonical(&key, &bytes).map_err(|why| {
                Error::msg(format!("the row of code entries of account {id}: {why}"))
            })
        })
        .transpose()?;
    Ok(Leaf::of_rows(id, code.as_ref(), entries.as_ref()))
}

/// THE END OF A BLOCK DOES NOT FAIL FROM WHAT A BLOCK HOLDS. Every row it
/// reads was held to its form where a block wrote it, and no block writes
/// a row of the tree but through this function: a service's put of one
/// is refused. (The tree's rows also come with a state delta, each held
/// to its form by [`validate`], and with a snapshot, whose rows are not
/// held one by one: the signed hash of the whole state stands for them,
/// gofractally/psibase#3379.) So whatever stops it (a row of the tree
/// that does not decode, a fork that is not there, a tree that is not the
/// one the header before names, a code row or a row of code entries that
/// is not of its form, the store itself) is this node's own state or
/// store, and says nothing of the block: it leaves here as the store's
/// failure ([`Error::Storage`]), which a node that produces and one that
/// follows both stop on, with the block neither produced nor marked. A
/// store with no room keeps its own kind.
///
/// The fork database gives the same class to a state of this node's own
/// store that is not the state of its head
/// (`fork_db::check_own_deployment_head`).
pub(crate) fn own(error: Error) -> Error {
    match error {
        Error::Other(text) => Error::Storage(format!("state tree: {}", &*text)),
        Error::Storage(text) => Error::Storage(format!("state tree: {text}")),
        other => other,
    }
}

/// The end of a block, before its merkle rows are closed: the leaf of each
/// account whose code row or row of code entries a transaction the block
/// kept put or removed (`Database::take_deployment_candidates`) is made
/// again from those rows. A leaf that is as it was is not written.
///
/// A number whose primary is 0 is no account: it is among the candidates
/// where a transaction removed a row it does not have, and it is not
/// looked at.
pub(crate) fn finish(db: &Database) -> Result<()> {
    let is_account = |account: &u64| AccountNumber::new(*account).base().value != 0;
    for account in db
        .take_deployment_candidates()
        .into_iter()
        .filter(is_account)
    {
        let leaf = leaf_of_rows(db, account)?.map(|leaf| value_hash(&leaf.row()).to_vec());
        let path = path(Kind::Code, account, &[]);
        if db.kv_get_raw(DbId::MerkleRows, &path)? != leaf {
            match leaf {
                Some(value) => db.kv_put_raw(DbId::MerkleRows, &path, &value)?,
                None => db.kv_remove_raw(DbId::MerkleRows, &path)?,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_candidate_is_the_account_of_a_code_row_or_of_a_row_of_code_entries() {
        let a = AccountNumber::from_exact("alice").unwrap();
        let code = psio::to_key(&psibase::code_key(a));
        let entries = psio::to_key(&psibase::code_entries_key(a));
        assert_eq!(candidate(DbId::Native, &code), Some(a.value));
        assert_eq!(candidate(DbId::Native, &entries), Some(a.value));
        // The same bytes in another database, a row of a service (the key
        // of the file store's root among them), another table of `native`,
        // another index, another length, the tree's own rows.
        let in_service = psio::to_key(&(AccountNumber::from_exact("ipfs").unwrap(), 5u16, 0u8, a));
        for (db, key) in [
            (DbId::Service, code.clone()),
            (DbId::WriteOnly, entries.clone()),
            (DbId::Service, in_service.clone()),
            (DbId::Native, in_service),
            (DbId::Native, psio::to_key(&psibase::status_key())),
            (DbId::Native, [&[0, 3, 0][..], &code[3..]].concat()),
            (DbId::Native, [&[0, 2, 1][..], &code[3..]].concat()),
            (DbId::Native, code[..10].to_vec()),
            (DbId::Native, [&code[..], &[0][..]].concat()),
        ] {
            assert_eq!(candidate(db, &key), None, "{db:?} {key:?}");
        }
    }
}
