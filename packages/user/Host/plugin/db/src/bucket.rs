use crate::exports::host::db::store::{Database, DbMode, GuestBucket, StorageDuration};
use crate::host::client::api::get_sender;
use crate::encrypted::EncryptedStore;
use crate::supervisor::bridge::intf::get_chain_id;
use regex::Regex;
use std::cell::RefCell;
use std::collections::HashMap;

pub mod host_buffer {
    use super::*;

    #[derive(Debug, Clone)]
    pub struct Op(pub Option<Vec<u8>>); // None for Delete, Some for Set

    fn get_buffer_key(db: &Database) -> String {
        format!("{:?}:{:?}", db.duration, db.mode)
    }

    thread_local! {
        static WRITE_BUFFERS: RefCell<HashMap<String, HashMap<String, Op>>> =
            RefCell::new(HashMap::new());
    }

    pub fn get(db: &Database, key: &str) -> Option<Vec<u8>> {
        let buffer_key = get_buffer_key(db);

        WRITE_BUFFERS.with(|buffers| {
            buffers
                .borrow()
                .get(&buffer_key)
                .and_then(|buffer| buffer.get(key))
                .and_then(|entry| entry.0.clone())
        })
    }

    pub fn exists(db: &Database, key: &str) -> bool {
        let buffer_key = get_buffer_key(db);

        WRITE_BUFFERS.with(|buffers| {
            buffers
                .borrow()
                .get(&buffer_key)
                .map_or(false, |buffer| buffer.contains_key(key))
        })
    }

    pub fn set(db: &Database, key: &str, value: &[u8]) {
        let buffer_key = get_buffer_key(db);

        WRITE_BUFFERS.with(|buffers| {
            let mut buffers_ref = buffers.borrow_mut();
            let buffer = buffers_ref.entry(buffer_key).or_insert_with(HashMap::new);

            buffer.insert(key.to_string(), Op(Some(value.to_vec())));
        });
    }

    pub fn remove(db: &Database, key: &str) {
        let buffer_key = get_buffer_key(db);

        WRITE_BUFFERS.with(|buffers| {
            let mut buffers_ref = buffers.borrow_mut();
            let buffer = buffers_ref.entry(buffer_key).or_insert_with(HashMap::new);

            buffer.insert(key.to_string(), Op(None));
        });
    }

    pub fn drain_all(mode: DbMode) -> Vec<(Database, HashMap<String, Op>)> {
        let mut results = Vec::new();

        for duration in [StorageDuration::Session, StorageDuration::Persistent] {
            let db = Database { duration, mode };

            let entries = WRITE_BUFFERS.with(|buffers| {
                let mut buffers_ref = buffers.borrow_mut();
                if let Some(buffer) = buffers_ref.get_mut(&get_buffer_key(&db)) {
                    buffer.drain().collect()
                } else {
                    HashMap::new()
                }
            });

            if !entries.is_empty() {
                results.push((db, entries));
            }
        }

        results
    }

    pub fn clear_all() {
        WRITE_BUFFERS.with(|buffers| {
            buffers.borrow_mut().clear();
        });
    }
}

// +---------------------+---------------------+---------------------+
// |                     |  NonTransactional   |    Transactional    |
// +---------------------+---------------------+---------------------+
// | Ephemeral           |      N/A            |        N/A          |
// +---------------------+---------------------+---------------------+
// | Session             |      Valid          |        Valid        |
// +---------------------+---------------------+---------------------+
// | Persistent          |      Valid          |        Valid        |
// +---------------------+---------------------+---------------------+
//
// The ephemeral database never is written to the host.
// The Non-transactional database is never written to the buffer, always directly to the host.
// The Transactional database is written to the buffer, flushed to host when instructed by `transact`

pub struct Bucket {
    bucket_id: String,
    db: Database,
}

impl Bucket {
    fn get_key(&self, key: &str) -> String {
        format!("{}:{}", self.bucket_id, key)
    }

    fn validate_key_size(&self, key: &str) {
        assert!(key.len() <= 256, "key must be <= 256 bytes");
    }

    fn validate_value_size(&self, value: &[u8]) {
        let max = match self.db.duration {
            // Never written to the host. A transaction under way is kept
            // here (Transact's open-transaction table), and one action of
            // the file store carries two parts of a file, 1 MiB each
            // (gofractally/psibase#2430): 8 MiB holds it in any encoding.
            StorageDuration::Ephemeral => 8 * 1024 * 1024,
            _ => 100 * 1024,                           // 100KB
        };
        assert!(
            value.len() <= max,
            "value exceeds size limit ({} bytes) for {:?}",
            max, self.db.duration
        );
    }

    fn validate_identifier(identifier: &str) {
        let valid_identifier_regex = Regex::new(r"^[0-9a-zA-Z_-]+$").unwrap();
        assert!(
            valid_identifier_regex.is_match(identifier),
            "Invalid bucket identifier: Identifier must conform to /^[0-9a-zA-Z_-]+$/",
        );
    }
}

impl GuestBucket for Bucket {
    fn new(db: Database, identifier: String) -> Self {
        Self::validate_identifier(&identifier);
        let service_account = get_sender();
        let mode = match db.mode {
            DbMode::NonTransactional => "non-trx",
            DbMode::Transactional => "trx",
        };
        let chain_id = get_chain_id();

        // The layout of a record's plaintext name (this and `get_key`) is mirrored by
        // `recordName` in packages/user/Supervisor/ui/src/host/token-reader.ts: change both or neither.
        let bucket_id = format!("{}:{}:{}:{}", chain_id, mode, service_account, identifier);
        Self { bucket_id, db }
    }

    fn get(&self, key: String) -> Option<Vec<u8>> {
        self.validate_key_size(&key);
        let prefixed_key = self.get_key(&key);

        match (self.db.duration, self.db.mode) {
            (StorageDuration::Ephemeral, _) => host_buffer::get(&self.db, &prefixed_key),
            (_, DbMode::NonTransactional) => {
                EncryptedStore::open().get(self.db.duration as u8, &prefixed_key)
            }
            (_, DbMode::Transactional) => {
                if host_buffer::exists(&self.db, &prefixed_key) {
                    host_buffer::get(&self.db, &prefixed_key)
                } else {
                    EncryptedStore::open().get(self.db.duration as u8, &prefixed_key)
                }
            }
        }
    }

    fn set(&self, key: String, value: Vec<u8>) {
        self.validate_key_size(&key);
        self.validate_value_size(&value);

        match (self.db.duration, self.db.mode) {
            (StorageDuration::Ephemeral, _) => {
                host_buffer::set(&self.db, &self.get_key(&key), &value);
            }
            (_, DbMode::NonTransactional) => {
                EncryptedStore::open().set(self.db.duration as u8, &self.get_key(&key), &value);
            }
            (_, DbMode::Transactional) => {
                host_buffer::set(&self.db, &self.get_key(&key), &value);
            }
        }
    }

    fn delete(&self, key: String) {
        self.validate_key_size(&key);

        match (self.db.duration, self.db.mode) {
            (StorageDuration::Ephemeral, _) => {
                host_buffer::remove(&self.db, &self.get_key(&key));
            }
            (_, DbMode::NonTransactional) => {
                EncryptedStore::open().remove(self.db.duration as u8, &self.get_key(&key));
            }
            (_, DbMode::Transactional) => {
                host_buffer::remove(&self.db, &self.get_key(&key));
            }
        }
    }

    fn exists(&self, key: String) -> bool {
        self.validate_key_size(&key);
        let prefixed_key = self.get_key(&key);

        match (self.db.duration, self.db.mode) {
            (StorageDuration::Ephemeral, _) => {
                // Doesn't matter if the key dne, or if it does but is a delete OP
                host_buffer::get(&self.db, &prefixed_key).is_some()
            }
            (_, DbMode::NonTransactional) => {
                EncryptedStore::open().exists(self.db.duration as u8, &prefixed_key)
            }
            (_, DbMode::Transactional) => {
                if host_buffer::exists(&self.db, &prefixed_key) {
                    host_buffer::get(&self.db, &prefixed_key).is_some()
                } else {
                    EncryptedStore::open().exists(self.db.duration as u8, &prefixed_key)
                }
            }
        }
    }
}
