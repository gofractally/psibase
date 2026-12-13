//! TEST SERVICE for storage billing (gofractally/psibase#2437): rows of a
//! size the test names, written, replaced and removed, in the objective
//! database and in the write-only one. A row is named by a number; its
//! stored key is the service's account (8 bytes), the number (1 byte) and
//! zeros up to the length asked for, so a test knows the whole stored key's
//! length and with it what the node bills the row as.
#![allow(non_snake_case)]

#[psibase::service(name = "t-storage")]
pub mod service {
    use psibase::{abort_message, kv_put_bytes, kv_remove_bytes, DbId, KvHandle, KvMode};

    /// The least a stored key is: the service's account and the row's number.
    const MIN_KEY: u32 = 9;

    fn prefix() -> Vec<u8> {
        psio::to_key(&SERVICE)
    }

    /// What is passed to the node as the key: the stored key less the
    /// handle's prefix.
    fn key(id: u8, key_len: u32) -> Vec<u8> {
        if key_len < MIN_KEY {
            abort_message("a stored key is at least 9 bytes");
        }
        let mut key = vec![0u8; (key_len - MIN_KEY + 1) as usize];
        key[0] = id;
        key
    }

    /// Writes the row `id`: a stored key of `key_len` bytes and a value of
    /// `value_len`. Replaces it if it is there.
    #[action]
    fn put(id: u8, key_len: u32, value_len: u32) {
        let handle = KvHandle::new(DbId::Service, &prefix(), KvMode::ReadWrite);
        kv_put_bytes(&handle, &key(id, key_len), &vec![7u8; value_len as usize]);
    }

    /// Removes the row `id` whose stored key is `key_len` bytes.
    #[action]
    fn remove(id: u8, key_len: u32) {
        let handle = KvHandle::new(DbId::Service, &prefix(), KvMode::ReadWrite);
        kv_remove_bytes(&handle, &key(id, key_len));
    }

    /// Removes the row `remove_id` and writes the row `put_id` with a value
    /// of `value_len`, in ONE action: bytes removed and bytes added in the
    /// same root action.
    #[action]
    fn swap(remove_id: u8, put_id: u8, key_len: u32, value_len: u32) {
        let handle = KvHandle::new(DbId::Service, &prefix(), KvMode::ReadWrite);
        kv_remove_bytes(&handle, &key(remove_id, key_len));
        kv_put_bytes(
            &handle,
            &key(put_id, key_len),
            &vec![7u8; value_len as usize],
        );
    }

    /// Writes the row `id` and removes it again, in one action: a row
    /// that exists for a moment.
    #[action]
    fn flash(id: u8, key_len: u32, value_len: u32) {
        let handle = KvHandle::new(DbId::Service, &prefix(), KvMode::ReadWrite);
        kv_put_bytes(&handle, &key(id, key_len), &vec![7u8; value_len as usize]);
        kv_remove_bytes(&handle, &key(id, key_len));
    }

    /// Writes the row `id` in the write-only database.
    #[action]
    fn put_wo(id: u8, key_len: u32, value_len: u32) {
        let handle = KvHandle::new(DbId::WriteOnly, &prefix(), KvMode::Write);
        kv_put_bytes(&handle, &key(id, key_len), &vec![7u8; value_len as usize]);
    }

    /// Fails: for a transaction that writes and then fails.
    #[action]
    fn fail() {
        abort_message("as asked");
    }
}
