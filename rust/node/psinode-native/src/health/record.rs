//! The health record: 384 bytes, little-endian, one a second
//! (`doc/node-files/health-ring.md`, "The record").
//!
//! [`Record`] is the record as numbers; [`Record::encode`] and
//! [`Record::decode`] are its bytes. The struct is `repr(C)` with every field
//! at the offset the format gives it (asserted below, field by field), but
//! the bytes are always written and read field by field, little-endian: the
//! layout of the struct in memory is never what goes to the file.
//!
//! # The check
//!
//! The u16 at offset 14 is the sum of the record's other 382 bytes (bytes 0
//! to 13 and 16 to 383), each taken as an unsigned 8-bit number, modulo
//! 65536. [`check_of`] computes it. A record whose stored check is not that
//! number is treated as an empty slot.

/// Bytes of one record.
pub const RECORD_SIZE: usize = 384;
/// Where the check lies.
pub const CHECK_OFFSET: usize = 14;

/// `flags`, bit by bit.
pub mod flags {
    /// The first record after the node started.
    pub const FIRST: u16 = 1 << 0;
    /// The clock was not ahead of the previous record's time when this one
    /// was taken (it stepped back, or the same second came twice).
    pub const CLOCK_BACK: u16 = 1 << 1;
    /// The node has no chain yet (no head block).
    pub const NO_CHAIN: u16 = 1 << 2;
    /// The six memory figures could not be measured: they are 0.
    pub const NO_MEMORY: u16 = 1 << 3;
    /// The process's storage read and written bytes are not available: 0.
    pub const NO_IO: u16 = 1 << 4;
    /// A machine figure (volume, machine memory, load) could not be read:
    /// the ones that could not are 0.
    pub const NO_MACHINE: u16 = 1 << 5;
    /// The store's figures are not available (offsets 168 to 355 are 0).
    pub const NO_STORE: u16 = 1 << 6;
    /// The recorder was off before this record.
    pub const WAS_OFF: u16 = 1 << 7;
}

/// How a field is reduced over the records of a bucket of a range
/// (`reduce.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    /// The bucket's start, in all three records.
    Time,
    /// Recomputed for each of the three records.
    Check,
    /// Minimum, maximum, and the mean rounded down.
    Stat,
    /// Minimum = the first record's value, maximum = mean = the last's.
    FirstLast,
    /// Minimum = AND of all, maximum = mean = OR of all.
    Flags,
    /// The last record's value in all three.
    Last,
    /// Reserved: 0.
    Zero,
}

/// One field of the record, for code that walks the record by table (the
/// reduction of a range, the example files).
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub offset: usize,
    /// 1, 2, 4 or 8.
    pub size: usize,
    pub rule: Rule,
}

macro_rules! record {
    ($( $offset:literal $name:ident : $ty:ident $rule:ident ; )*) => {
        /// The record as numbers. Field names are the format's, with `_`.
        #[repr(C)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
        pub struct Record {
            $( pub $name: $ty, )*
            /// Offsets 356 to 383: zero.
            pub reserved: [u8; 28],
        }
        $( const _: () = assert!(core::mem::offset_of!(Record, $name) == $offset); )*
        const _: () = assert!(core::mem::offset_of!(Record, reserved) == 356);
        const _: () = assert!(core::mem::size_of::<Record>() == RECORD_SIZE);

        /// Every field, in the order of the bytes. The 28 reserved bytes at
        /// the end are not in the table.
        pub const FIELDS: &[Field] = &[
            $( Field {
                name: stringify!($name),
                offset: $offset,
                size: core::mem::size_of::<$ty>(),
                rule: Rule::$rule,
            }, )*
        ];

        impl Record {
            /// The record's bytes, with the check computed. Whatever
            /// `check` and the reserved fields hold is not written: the
            /// check is the sum, the reserved bytes are 0.
            pub fn encode(&self) -> [u8; RECORD_SIZE] {
                let mut out = [0u8; RECORD_SIZE];
                $( if !matches!(Rule::$rule, Rule::Zero | Rule::Check) {
                    out[$offset..$offset + core::mem::size_of::<$ty>()]
                        .copy_from_slice(&self.$name.to_le_bytes());
                } )*
                let check = check_of(&out);
                out[CHECK_OFFSET..CHECK_OFFSET + 2].copy_from_slice(&check.to_le_bytes());
                out
            }

            /// The numbers of `bytes`, whatever its check says
            /// ([`is_valid`] says whether it is a record at all).
            pub fn decode(bytes: &[u8; RECORD_SIZE]) -> Record {
                let mut reserved = [0u8; 28];
                reserved.copy_from_slice(&bytes[356..]);
                Record {
                    $( $name: $ty::from_le_bytes(
                        bytes[$offset..$offset + core::mem::size_of::<$ty>()].try_into().expect("the field's size"),
                    ), )*
                    reserved,
                }
            }

            /// Each field's name and value, in the order of the bytes (for
            /// the example files).
            pub fn values(&self) -> Vec<(&'static str, u64)> {
                vec![ $( (stringify!($name), self.$name as u64), )* ]
            }

            /// Sets the field called `name`; `false` if there is none.
            pub fn set(&mut self, name: &str, value: u64) -> bool {
                match name {
                    $( stringify!($name) => self.$name = value as $ty, )*
                    _ => return false,
                }
                true
            }
        }
    };
}

record! {
      0 time: u64 Time;
      8 seq: u32 FirstLast;
     12 flags: u16 Flags;
     14 check: u16 Check;
    // chain
     16 head_block: u32 FirstLast;
     20 blocks_applied: u32 Stat;
     24 transactions_applied: u32 Stat;
     28 head_block_time: u32 FirstLast;
     32 worst_block_us: u32 Stat;
     36 worst_block_number: u32 FirstLast;
     40 largest_block_bytes: u32 Stat;
     44 irreversible_block: u32 FirstLast;
     48 peers: u16 Stat;
     50 http_connections: u16 Stat;
     52 websockets: u32 Stat;
     56 requests: u32 Stat;
     60 request_time_us: u32 Stat;
    // process
     64 memory_database: u64 Stat;
     72 memory_code: u64 Stat;
     80 memory_data: u64 Stat;
     88 memory_wasm_memory: u64 Stat;
     96 memory_wasm_code: u64 Stat;
    104 memory_unclassified: u64 Stat;
    112 cpu_user_us: u32 Stat;
    116 cpu_system_us: u32 Stat;
    120 threads: u16 Stat;
    122 zero_122: u16 Zero;
    124 major_page_faults: u32 Stat;
    // disk and machine
    128 volume_size: u64 Stat;
    136 volume_free: u64 Stat;
    144 read_bytes: u32 Stat;
    148 written_bytes: u32 Stat;
    152 machine_memory_mib: u32 Stat;
    156 machine_memory_free_mib: u32 Stat;
    160 load_x100: u16 Stat;
    162 cpus: u16 Stat;
    164 zero_164: u32 Zero;
    // store
    168 store_size: u64 Stat;
    176 store_limit: u64 Stat;
    184 limit_kind: u8 Last;
    185 cannot_grow: u8 Last;
    186 compactor: u8 Last;
    187 prior_shutdown: u8 Last;
    188 sessions: u16 Stat;
    190 recycled_queue: u16 Stat;
    192 segments: u32 Stat;
    196 segments_free: u32 Stat;
    200 segments_active: u32 Stat;
    204 segments_read_only: u32 Stat;
    208 segments_pending: u32 Stat;
    212 segments_queued: u32 Stat;
    216 segments_pinned: u32 Stat;
    220 segments_compactable: u32 Stat;
    224 reclaimable: u64 Stat;
    232 oldest_reader_lag: u32 Stat;
    236 compactor_heartbeat_age_ms: u32 Stat;
    240 store_written: u32 Stat;
    244 mlock_failures: u16 Stat;
    246 control_block_zones: u16 Stat;
    248 cache_difficulty: u32 Stat;
    252 store_compacted: u32 Stat;
    // store operations, in the order of the store's `session_ops.bin`
    256 op_cursor_get: u32 Stat;
    260 op_cursor_find: u32 Stat;
    264 op_cursor_lower_bound: u32 Stat;
    268 op_cursor_upper_bound: u32 Stat;
    272 op_cursor_seek: u32 Stat;
    276 op_cursor_next: u32 Stat;
    280 op_cursor_prev: u32 Stat;
    284 op_cursor_value: u32 Stat;
    288 op_cursor_value_size: u32 Stat;
    292 op_cursor_count_keys: u32 Stat;
    296 op_cursor_key_info: u32 Stat;
    300 op_txn_get: u32 Stat;
    304 op_txn_lower_bound: u32 Stat;
    308 op_txn_upper_bound: u32 Stat;
    312 op_txn_insert: u32 Stat;
    316 op_txn_update: u32 Stat;
    320 op_txn_upsert: u32 Stat;
    324 op_txn_upsert_sorted: u32 Stat;
    328 op_txn_remove: u32 Stat;
    332 op_txn_remove_range_any: u32 Stat;
    336 op_txn_remove_range_counted: u32 Stat;
    340 op_tree_upsert: u32 Stat;
    344 op_tree_remove: u32 Stat;
    348 op_tree_remove_range_any: u32 Stat;
    352 op_tree_remove_range_counted: u32 Stat;
}

/// Kinds of store operation in the record.
pub const OPERATIONS: usize = 25;
/// Where the first operation count lies; each is a u32.
pub const OPERATIONS_OFFSET: usize = 256;
const _: () = assert!(OPERATIONS_OFFSET + 4 * OPERATIONS == 356);

impl Record {
    /// Sets operation count `kind` (0 to 24, the store's order).
    pub fn set_operation(&mut self, kind: usize, count: u32) {
        let field = FIELDS
            .iter()
            .find(|f| f.offset == OPERATIONS_OFFSET + 4 * kind)
            .expect("an operation kind below 25");
        self.set(field.name, count as u64);
    }
    /// Operation count `kind`.
    pub fn operation(&self, kind: usize) -> u32 {
        let bytes = self.encode();
        read(&bytes, OPERATIONS_OFFSET + 4 * kind, 4) as u32
    }
}

/// The check of a record's bytes: the sum of bytes 0 to 13 and 16 to 383,
/// each as an unsigned 8-bit number, modulo 65536.
pub fn check_of(bytes: &[u8; RECORD_SIZE]) -> u16 {
    let mut sum = 0u32;
    for (at, byte) in bytes.iter().enumerate() {
        if at != CHECK_OFFSET && at != CHECK_OFFSET + 1 {
            sum += *byte as u32;
        }
    }
    (sum % 65536) as u16
}

/// The time field of a record's bytes.
pub fn time_of(bytes: &[u8; RECORD_SIZE]) -> u64 {
    u64::from_le_bytes(bytes[0..8].try_into().expect("8 bytes"))
}

/// Whether `bytes` is a record: its time is not 0 and its check is right.
pub fn is_valid(bytes: &[u8; RECORD_SIZE]) -> bool {
    time_of(bytes) != 0
        && u16::from_le_bytes([bytes[CHECK_OFFSET], bytes[CHECK_OFFSET + 1]]) == check_of(bytes)
}

/// The unsigned little-endian number of `size` bytes at `offset`.
pub fn read(bytes: &[u8], offset: usize, size: usize) -> u64 {
    let mut wide = [0u8; 8];
    wide[..size].copy_from_slice(&bytes[offset..offset + size]);
    u64::from_le_bytes(wide)
}

/// Writes `value` as `size` little-endian bytes at `offset`.
pub fn write(bytes: &mut [u8], offset: usize, size: usize, value: u64) {
    bytes[offset..offset + size].copy_from_slice(&value.to_le_bytes()[..size]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_covers_the_record_without_gaps_or_overlaps() {
        let mut at = 0;
        for field in FIELDS {
            assert_eq!(field.offset, at, "{}", field.name);
            assert!(matches!(field.size, 1 | 2 | 4 | 8));
            assert_eq!(
                field.offset % field.size,
                0,
                "{} is not aligned",
                field.name
            );
            at += field.size;
        }
        assert_eq!(at, 356);
        assert_eq!(
            FIELDS
                .iter()
                .filter(|f| f.offset >= OPERATIONS_OFFSET)
                .count(),
            OPERATIONS
        );
    }

    #[test]
    fn a_record_round_trips_and_every_field_lands_at_its_offset() {
        let mut record = Record::default();
        for (i, field) in FIELDS.iter().enumerate() {
            // a value with a different byte in every position of the field
            let value = 0x0807_0605_0403_0201u64.wrapping_mul(i as u64 + 1)
                & (u64::MAX >> (64 - 8 * field.size));
            assert!(record.set(field.name, value));
        }
        let bytes = record.encode();
        for (i, field) in FIELDS.iter().enumerate() {
            let value = 0x0807_0605_0403_0201u64.wrapping_mul(i as u64 + 1)
                & (u64::MAX >> (64 - 8 * field.size));
            let expected = match field.rule {
                Rule::Zero => 0,
                Rule::Check => check_of(&bytes) as u64,
                _ => value,
            };
            assert_eq!(
                read(&bytes, field.offset, field.size),
                expected,
                "{}",
                field.name
            );
        }
        assert!(bytes[356..].iter().all(|b| *b == 0));
        assert!(is_valid(&bytes));
        let back = Record::decode(&bytes);
        assert_eq!(back.encode(), bytes);
        assert_eq!(back.time, record.time);
        assert_eq!(
            back.op_tree_remove_range_counted,
            record.op_tree_remove_range_counted
        );
        for kind in 0..OPERATIONS {
            assert_eq!(back.operation(kind), read(&bytes, 256 + 4 * kind, 4) as u32);
        }
    }

    #[test]
    fn the_check_is_the_byte_sum_modulo_65536() {
        let mut bytes = [0u8; RECORD_SIZE];
        assert_eq!(check_of(&bytes), 0);
        assert!(!is_valid(&bytes), "time 0 is an empty slot");
        bytes.fill(0xff);
        // 382 bytes of 255 = 97410 = 65536 + 31874; the check's own bytes do not count
        assert_eq!(check_of(&bytes), 31874);
        bytes[CHECK_OFFSET] = 0;
        bytes[CHECK_OFFSET + 1] = 0;
        assert_eq!(check_of(&bytes), 31874);
        assert!(!is_valid(&bytes));
        bytes[CHECK_OFFSET..CHECK_OFFSET + 2].copy_from_slice(&31874u16.to_le_bytes());
        assert!(is_valid(&bytes));
        // one changed byte anywhere else is seen
        bytes[200] ^= 1;
        assert!(!is_valid(&bytes));
    }
}
