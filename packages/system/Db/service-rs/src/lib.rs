//! The `db` service: who may open which database, and the header reads of
//! the block log. The Rust form of `../../src/Db.cpp`; the rules, their
//! order and the texts of the refusals are that file's.

#[allow(non_snake_case)]
#[psibase::service(name = "db")]
pub mod service {
    use psibase::services::db::{BlockHeaderRead, BlockLogRange};
    use psibase::*;

    // kvOpen with the mode as the caller gave it (a number that is no mode
    // is the node's to refuse, as it is for the C++ service).
    #[link(wasm_import_module = "env")]
    extern "C" {
        #[allow(clashing_extern_declarations)]
        fn kvOpen(db: u32, prefix: *const u8, len: u32, mode: u32) -> u32;
    }

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn is_write(mode: u8) -> bool {
        mode == 2 || mode == 3
    }

    fn native() -> KvHandle {
        KvHandle::open_direct(DbId::Native, &[], KvMode::Read)
    }

    fn is_privileged(sender: AccountNumber) -> bool {
        kv_get::<CodeRow, _>(&native(), &code_key(sender))
            .ok()
            .flatten()
            .is_some_and(|row| row.flags & CodeRow::IS_PRIVILEGED != 0)
    }

    fn db_name(db: DbId) -> String {
        let name = match db {
            DbId::Service => "service",
            DbId::WriteOnly => "writeOnly",
            DbId::Native => "native",
            DbId::BlockLog => "blockLog",
            DbId::BlockProof => "blockProof",
            DbId::Events1 => "events1",
            DbId::Events2 => "events2",
            DbId::Events3 => "events3",
            DbId::Subjective => "subjective",
            DbId::NativeSubjective => "nativeSubjective",
            DbId::Session => "session",
            DbId::NativeSession => "nativeSession",
            DbId::Temporary => "temporary",
            DbId::BlockConfirm => "blockConfirm",
            DbId::ProducerChange => "producerChange",
            DbId::FirstBlock => "firstBlock",
            DbId::DeltaReveal => "deltaReveal",
            other => return (other as u32).to_string(),
        };
        name.to_string()
    }

    fn db_error(sender: AccountNumber, db: DbId, verb: &str) -> ! {
        abort_message(&format!("{} cannot {} db {}", sender, verb, db_name(db)))
    }

    fn prefix_error(sender: AccountNumber, prefix: &[u8], verb: &str) -> ! {
        let mut message = format!("{} cannot {} another service's prefix", sender, verb);
        if prefix.len() >= 8 {
            let service = u64::from_be_bytes(prefix[..8].try_into().unwrap());
            message += ": ";
            message += &AccountNumber::new(service).to_string();
            if prefix.len() >= 10 {
                message += ":";
                message += &u16::from_be_bytes([prefix[8], prefix[9]]).to_string();
            }
        }
        abort_message(&message)
    }

    // The read rule of `service`: a caller reads under its own account and
    // under the other sub-accounts of the same primary account.
    fn check_read_prefix(sender: AccountNumber, prefix: &[u8]) {
        let expected = sender.value.to_be_bytes();
        if !prefix.starts_with(&expected[..7]) {
            prefix_error(sender, prefix, "read from");
        }
    }

    #[action]
    fn open(db: u32, prefix: Vec<u8>, mode: u8) -> u32 {
        let sender = get_sender();
        // (the number as the caller gave it: one that is no database is
        // refused here, by its number)
        let Some(db) = DbId::from_u32(db) else {
            abort_message(&format!("{} cannot open db {}", sender, db))
        };
        match db {
            DbId::Service | DbId::WriteOnly => {
                if is_write(mode) {
                    if !prefix.starts_with(&sender.value.to_be_bytes()) {
                        prefix_error(sender, &prefix, "write to");
                    }
                } else {
                    check_read_prefix(sender, &prefix);
                }
            }
            DbId::Native => {
                if is_write(mode) && !is_privileged(sender) {
                    db_error(sender, db, "write");
                }
            }
            // Rows of the block log hold other accounts' transactions. No
            // service is given them: headers are read with blockHeader and
            // blockHeaders.
            DbId::BlockLog => {
                if !is_privileged(sender) {
                    db_error(sender, db, "open");
                }
                if is_write(mode) {
                    db_error(sender, db, "write");
                }
            }
            // What proves this chain's blocks to another chain: read only,
            // for `merkle+1` and privileged services.
            _ if db == DbId::BlockProof || db.is_node_record() => {
                if !(sender == account!("merkle+1") || is_privileged(sender)) {
                    db_error(sender, db, "open");
                }
                if is_write(mode) {
                    db_error(sender, db, "write");
                }
            }
            // An index thread's database, from outside the thread: read
            // only, by the read rule of `service`.
            DbId::Events1 | DbId::Events2 | DbId::Events3 => {
                if is_write(mode) {
                    db_error(sender, db, "write");
                }
                check_read_prefix(sender, &prefix);
            }
            _ => db_error(sender, db, "open"),
        }
        let handle =
            unsafe { kvOpen(db as u32, prefix.as_ptr(), prefix.len() as u32, mode as u32) };
        // The answer is the handle's place among the exported ones
        let exported = psio::to_pssz(&vec![handle]);
        unsafe { native_raw::exportHandles(exported.as_ptr(), exported.len() as u32) };
        0
    }

    // THE HEADER READS
    //
    // A row of the block log is megabytes for a large block. A row is never
    // taken into memory: the node is asked for the few bytes that say where
    // the header is, and then for the header.

    const HEADER_PREFIX: usize = 5;
    const PREVIOUS_END: usize = 4 + 32;
    const MAX_BLOCK_HEADERS: u32 = 1024;
    const MAX_BLOCK_HEADER_BYTES: u64 = 1024 * 1024;

    struct BlockLog(KvHandle);

    impl BlockLog {
        fn new() -> BlockLog {
            BlockLog(KvHandle::open_direct(DbId::BlockLog, &[], KvMode::Read))
        }

        // The size of the row of `block_num` and of the header in it
        fn seek(&self, block_num: u32) -> Option<(u32, u32)> {
            let mut prefix = [0u8; HEADER_PREFIX];
            let row = kv_get_into(&self.0, &block_num.to_be_bytes(), &mut prefix, 0)? as u64;
            let header = u32::from_le_bytes([prefix[1], prefix[2], prefix[3], prefix[4]]);
            // the header, the proof hash and at least one byte for each part
            check(
                row >= HEADER_PREFIX as u64
                    && prefix[0] == 1
                    && HEADER_PREFIX as u64 + header as u64 + 32 + 3 <= row,
                "block log row is not a block",
            );
            Some((row as u32, header))
        }

        // `size` bytes of the header of `block_num`
        fn header(&self, block_num: u32, size: usize) -> Vec<u8> {
            let mut header = vec![0u8; size];
            if size != 0 {
                kv_get_into(
                    &self.0,
                    &block_num.to_be_bytes(),
                    &mut header,
                    HEADER_PREFIX as u32,
                );
            }
            header
        }

        fn read(&self, block_num: u32) -> Option<BlockHeaderRead> {
            let (size, header) = self.seek(block_num)?;
            Some(BlockHeaderRead {
                id: Default::default(),
                header: self.header(block_num, header as usize),
                size,
            })
        }

        // The id of `block_num`, which the log holds. It is not worked out
        // here: the block after names it (`previous`), and for the newest
        // block the status row has it.
        fn id_of(&self, block_num: u32, block: &BlockHeaderRead) -> Checksum256 {
            if let Some(next) = block_num.checked_add(1) {
                if let Some((_, header)) = self.seek(next) {
                    check(
                        header as usize >= PREVIOUS_END,
                        "block log row is not a block",
                    );
                    return previous(&self.header(next, PREVIOUS_END));
                }
            }
            let status = kv_get::<StatusRow, _>(&native(), &status_key())
                .ok()
                .flatten();
            if let Some(head) = status.and_then(|status| status.head) {
                if head.header.blockNum == block_num {
                    return head.blockId;
                }
            }
            block_id(&psio::from_pssz::<BlockHeader>(&block.header).unwrap())
        }
    }

    // A packed BlockHeader begins with four bytes that say how long its
    // fixed part is, and that part begins with `previous`.
    fn previous(header: &[u8]) -> Checksum256 {
        check(header.len() >= PREVIOUS_END, "not a block header");
        let mut id = [0u8; 32];
        id.copy_from_slice(&header[4..PREVIOUS_END]);
        id.into()
    }

    fn block_num_of_key(key: &[u8]) -> u32 {
        check(key.len() == 4, "not a key of the block log");
        u32::from_be_bytes([key[0], key[1], key[2], key[3]])
    }

    /// The header of block `blockNum`, or nothing if the block log does
    /// not hold that block.
    #[action]
    fn blockHeader(blockNum: u32) -> Option<BlockHeaderRead> {
        let log = BlockLog::new();
        let mut result = log.read(blockNum)?;
        result.id = log.id_of(blockNum, &result);
        Some(result)
    }

    /// The headers of up to `count` blocks from `first` on, in order. It
    /// stops at the first block the log does not hold.
    #[action]
    fn blockHeaders(first: u32, count: u32) -> Vec<BlockHeaderRead> {
        let mut result: Vec<BlockHeaderRead> = Vec::new();
        let log = BlockLog::new();
        let count = count.min(MAX_BLOCK_HEADERS) as usize;
        let mut bytes = 0u64;
        let mut block_num = first;
        while result.len() < count {
            let Some((size, header)) = log.seek(block_num) else {
                break;
            };
            if !result.is_empty() && bytes + header as u64 > MAX_BLOCK_HEADER_BYTES {
                break;
            }
            let read = BlockHeaderRead {
                id: Default::default(),
                header: log.header(block_num, header as usize),
                size,
            };
            bytes += header as u64;
            // Each block names the one before it
            if let Some(last) = result.last_mut() {
                last.id = previous(&read.header);
            }
            result.push(read);
            if block_num == u32::MAX {
                break;
            }
            block_num += 1;
        }
        if !result.is_empty() {
            let last = first + (result.len() - 1) as u32;
            let id = log.id_of(last, result.last().unwrap());
            result.last_mut().unwrap().id = id;
        }
        result
    }

    /// The oldest and the newest block the block log holds, or nothing if
    /// it is empty.
    #[action]
    fn blockRange() -> Option<BlockLogRange> {
        let log = BlockLog::new();
        // One row from each end, and none of its value
        let mut first = kv_scan(&log.0, &[], &[], 0, 1, 0);
        let mut last = kv_scan(&log.0, &[], &[], native_raw::SCAN_REVERSE, 1, 0);
        Some(BlockLogRange {
            first: block_num_of_key(&first.keys.0.pop()?.0),
            last: block_num_of_key(&last.keys.0.pop()?.0),
        })
    }
}
