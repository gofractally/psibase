//! A range of the ring reduced to buckets (`doc/node-files/health-ring.md`,
//! "A range"), and the frames of the stream ("The stream").

use super::record::{check_of, read, time_of, write, Rule, CHECK_OFFSET, FIELDS, RECORD_SIZE};
use super::ring::Ring;
use std::io;

pub const MAX_POINTS: u64 = 2000;
/// Bytes of the answer's header and of one bucket.
pub const RANGE_HEADER_SIZE: usize = 16;
pub const BUCKET_SIZE: usize = 8 + 3 * RECORD_SIZE;

/// A range as asked for, checked: what the answer's header will say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RangePlan {
    /// The first bucket's start (the request's `from`, moved forward if the
    /// range was wider than the ring).
    pub start: u64,
    /// Seconds per bucket.
    pub length: u32,
    pub buckets: u32,
}

/// Checks a request and lays out its buckets. `Err` is the reason for the
/// `400`.
///
/// * `from < to`, `1 <= points <= 2000`;
/// * a range wider than the ring is clipped to its last `capacity` seconds:
///   `from = to - capacity`;
/// * bucket length = max(1, ceil((to - from) / points));
/// * buckets = ceil((to - from) / length), which is at most `points`.
///
/// Bucket `i` covers `[start + i*length, start + (i+1)*length)`, whole: the
/// last bucket may reach past `to` by up to `length - 1` seconds, and takes
/// the records that lie there.
pub fn plan(from: u64, to: u64, points: u64, capacity: u32) -> Result<RangePlan, &'static str> {
    if from >= to {
        return Err("from must be less than to");
    }
    if !(1..=MAX_POINTS).contains(&points) {
        return Err("points must be 1 to 2000");
    }
    let from = from.max(to - (to - from).min(capacity as u64));
    let span = to - from;
    let length = span.div_ceil(points).max(1);
    Ok(RangePlan {
        start: from,
        length: length as u32,
        buckets: span.div_ceil(length) as u32,
    })
}

/// The records of one bucket being reduced.
struct Bucket {
    count: u32,
    first: [u8; RECORD_SIZE],
    last: [u8; RECORD_SIZE],
    min: [u64; FIELDS.len()],
    max: [u64; FIELDS.len()],
    sum: [u128; FIELDS.len()],
    and: u64,
    or: u64,
}

impl Bucket {
    fn new() -> Bucket {
        Bucket {
            count: 0,
            first: [0; RECORD_SIZE],
            last: [0; RECORD_SIZE],
            min: [u64::MAX; FIELDS.len()],
            max: [0; FIELDS.len()],
            sum: [0; FIELDS.len()],
            and: u64::MAX,
            or: 0,
        }
    }
    /// Records come oldest first.
    fn add(&mut self, record: &[u8; RECORD_SIZE]) {
        if self.count == 0 {
            self.first = *record;
        }
        self.last = *record;
        self.count += 1;
        for (i, field) in FIELDS.iter().enumerate() {
            let value = read(record, field.offset, field.size);
            match field.rule {
                Rule::Stat => {
                    self.min[i] = self.min[i].min(value);
                    self.max[i] = self.max[i].max(value);
                    self.sum[i] += value as u128;
                }
                Rule::Flags => {
                    self.and &= value;
                    self.or |= value;
                }
                _ => {}
            }
        }
    }
    /// `count u32, zero u32, minimum, maximum, mean`.
    fn finish(&self, start: u64, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.count.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        if self.count == 0 {
            out.resize(out.len() + 3 * RECORD_SIZE, 0);
            return;
        }
        let mut records = [[0u8; RECORD_SIZE]; 3];
        for (i, field) in FIELDS.iter().enumerate() {
            let of_first = read(&self.first, field.offset, field.size);
            let of_last = read(&self.last, field.offset, field.size);
            let values: [u64; 3] = match field.rule {
                Rule::Time => [start; 3],
                Rule::Stat => [
                    self.min[i],
                    self.max[i],
                    (self.sum[i] / self.count as u128) as u64,
                ],
                Rule::FirstLast => [of_first, of_last, of_last],
                Rule::Flags => [self.and & 0xffff, self.or, self.or],
                Rule::Last => [of_last; 3],
                Rule::Check | Rule::Zero => [0; 3],
            };
            for (record, value) in records.iter_mut().zip(values) {
                write(record, field.offset, field.size, value);
            }
        }
        for record in &mut records {
            let check = check_of(record);
            record[CHECK_OFFSET..CHECK_OFFSET + 2].copy_from_slice(&check.to_le_bytes());
            out.extend_from_slice(record);
        }
    }
}

/// Reduces records to the answer of a range. `records` gives every record
/// of the seconds `[first, last)` it is asked for, oldest first.
pub fn reduce<E>(
    plan: &RangePlan,
    mut records: impl FnMut(u64, u64, &mut dyn FnMut(&[u8; RECORD_SIZE])) -> Result<(), E>,
) -> Result<Vec<u8>, E> {
    let mut out = Vec::with_capacity(RANGE_HEADER_SIZE + plan.buckets as usize * BUCKET_SIZE);
    out.extend_from_slice(&plan.start.to_le_bytes());
    out.extend_from_slice(&plan.length.to_le_bytes());
    out.extend_from_slice(&plan.buckets.to_le_bytes());
    for i in 0..plan.buckets as u64 {
        let start = plan.start + i * plan.length as u64;
        let mut bucket = Bucket::new();
        records(start, start + plan.length as u64, &mut |record| {
            debug_assert!((start..start + plan.length as u64).contains(&time_of(record)));
            bucket.add(record)
        })?;
        bucket.finish(start, &mut out);
    }
    Ok(out)
}

/// The answer of `GET /native/admin/health/range` from a ring file.
pub fn range(ring: &Ring, plan: &RangePlan) -> io::Result<Vec<u8>> {
    reduce(plan, |first, last, each| ring.for_each(first, last, each))
}

/// The stream's frames. Every frame is one binary WebSocket message whose
/// first byte is its type.
pub mod frame {
    use super::RECORD_SIZE;

    pub const RECORD: u8 = 1;
    pub const BACKFILL: u8 = 2;
    pub const SEGMENTS: u8 = 3;
    pub const NOTICE: u8 = 4;
    /// Seconds of history sent after a client connects.
    pub const BACKFILL_SECONDS: u64 = 300;
    /// The least seconds between two segment frames.
    pub const SEGMENTS_EVERY: u64 = 10;
    /// The notice when the recorder is off. Exactly this text.
    pub const NOTICE_OFF: &str = "recorder off";
    /// What the notice of a failed write starts with; the system's words
    /// for the failure follow.
    pub const NOTICE_WRITE_ERROR: &str = "write error: ";

    /// One segment as the store reports it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub struct Segment {
        /// The store's flags (1 read-only, 2 pinned, 4 active, 8 pending,
        /// 16 free, 32 queued).
        pub flags: u32,
        /// Bytes freed in the segment.
        pub freed: u32,
        /// The segment's age stamp: milliseconds of the store's clock (the
        /// machine's monotonic clock; see the format document).
        pub vage_ms: u64,
    }

    /// Type 1: the record.
    pub fn record(record: &[u8; RECORD_SIZE]) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + RECORD_SIZE);
        out.push(RECORD);
        out.extend_from_slice(record);
        out
    }

    /// Type 2: `u32 count`, then the records, oldest first.
    pub fn backfill(records: &[[u8; RECORD_SIZE]]) -> Vec<u8> {
        let mut out = Vec::with_capacity(5 + records.len() * RECORD_SIZE);
        out.push(BACKFILL);
        out.extend_from_slice(&(records.len() as u32).to_le_bytes());
        for record in records {
            out.extend_from_slice(record);
        }
        out
    }

    /// The first word of a segment's entry: the flags' low 6 bits, and the
    /// freed bytes divided by 64 (rounded down) in the high 26.
    pub fn segment_word(segment: &Segment) -> u32 {
        (segment.flags & 0x3f) | ((segment.freed / 64) << 6)
    }

    /// The second word: the segment's age in whole seconds at `now_ms` of
    /// the store's clock. 0 if the segment has no stamp (0) or a stamp
    /// ahead of the clock (written before the machine restarted); at most
    /// 4294967295.
    pub fn segment_age(segment: &Segment, now_ms: u64) -> u32 {
        if segment.vage_ms == 0 || segment.vage_ms > now_ms {
            0
        } else {
            ((now_ms - segment.vage_ms) / 1000).min(u32::MAX as u64) as u32
        }
    }

    /// Type 3: `u32 unix seconds, u32 count`, then 8 bytes per segment.
    pub fn segments(unix_seconds: u64, now_ms: u64, segments: &[Segment]) -> Vec<u8> {
        let mut out = Vec::with_capacity(9 + segments.len() * 8);
        out.push(SEGMENTS);
        out.extend_from_slice(&(unix_seconds as u32).to_le_bytes());
        out.extend_from_slice(&(segments.len() as u32).to_le_bytes());
        for segment in segments {
            out.extend_from_slice(&segment_word(segment).to_le_bytes());
            out.extend_from_slice(&segment_age(segment, now_ms).to_le_bytes());
        }
        out
    }

    /// Type 4: UTF-8 text.
    pub fn notice(text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + text.len());
        out.push(NOTICE);
        out.extend_from_slice(text.as_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::record::{flags, is_valid, Record};
    use super::*;

    fn bucket_of(answer: &[u8], i: usize) -> (u32, Record, Record, Record) {
        let at = RANGE_HEADER_SIZE + i * BUCKET_SIZE;
        let record = |n: usize| {
            let bytes: [u8; RECORD_SIZE] = answer
                [at + 8 + n * RECORD_SIZE..at + 8 + (n + 1) * RECORD_SIZE]
                .try_into()
                .unwrap();
            Record::decode(&bytes)
        };
        assert_eq!(answer[at + 4..at + 8], [0; 4]);
        (
            u32::from_le_bytes(answer[at..at + 4].try_into().unwrap()),
            record(0),
            record(1),
            record(2),
        )
    }
    fn from_list(list: &[Record], plan: &RangePlan) -> Vec<u8> {
        reduce::<()>(plan, |first, last, each| {
            for r in list.iter().filter(|r| (first..last).contains(&r.time)) {
                each(&r.encode());
            }
            Ok(())
        })
        .unwrap()
    }

    #[test]
    fn requests_are_checked_and_laid_out() {
        assert_eq!(plan(10, 10, 5, 100), Err("from must be less than to"));
        assert_eq!(plan(11, 10, 5, 100), Err("from must be less than to"));
        assert_eq!(plan(1, 10, 0, 100), Err("points must be 1 to 2000"));
        assert_eq!(plan(1, 10, 2001, 100), Err("points must be 1 to 2000"));
        // one bucket
        assert_eq!(
            plan(100, 160, 1, 1000),
            Ok(RangePlan {
                start: 100,
                length: 60,
                buckets: 1
            })
        );
        // more points than seconds: one second each
        assert_eq!(
            plan(100, 110, 2000, 1000),
            Ok(RangePlan {
                start: 100,
                length: 1,
                buckets: 10
            })
        );
        // ceil(100 / 7) = 15, ceil(100 / 15) = 7; the last bucket reaches 5 seconds past `to`
        assert_eq!(
            plan(0, 100, 7, 1000),
            Ok(RangePlan {
                start: 0,
                length: 15,
                buckets: 7
            })
        );
        // ceil(10 / 4) = 3, ceil(10 / 3) = 4
        assert_eq!(
            plan(0, 10, 4, 1000),
            Ok(RangePlan {
                start: 0,
                length: 3,
                buckets: 4
            })
        );
        // fewer buckets than points: ceil(10 / 6) = 2, ceil(10 / 2) = 5
        assert_eq!(
            plan(0, 10, 6, 1000),
            Ok(RangePlan {
                start: 0,
                length: 2,
                buckets: 5
            })
        );
        // wider than the ring: the last `capacity` seconds
        assert_eq!(
            plan(0, 5000, 10, 1000),
            Ok(RangePlan {
                start: 4000,
                length: 100,
                buckets: 10
            })
        );
        // a week at 2000 points
        assert_eq!(
            plan(1_000_000, 1_604_800, 2000, 604_800),
            Ok(RangePlan {
                start: 1_000_000,
                length: 303,
                buckets: 1997
            })
        );
    }

    #[test]
    fn each_field_is_reduced_by_its_rule() {
        let record = |time: u64, n: u32| Record {
            time,
            seq: 100 + n,
            flags: if n == 0 {
                flags::FIRST | flags::NO_IO
            } else {
                flags::NO_IO | flags::CLOCK_BACK << (n & 1)
            },
            head_block: 50 + n,
            head_block_time: 7000 + n,
            irreversible_block: 48 + n,
            blocks_applied: n,
            worst_block_us: 10 * (3 - n),
            worst_block_number: 50 + n,
            peers: (3 - n) as u16,
            memory_database: u64::MAX - n as u64,
            store_size: 1 << 40,
            limit_kind: n as u8,
            cannot_grow: (n == 1) as u8,
            compactor: (n != 2) as u8,
            prior_shutdown: 255 - n as u8,
            op_txn_upsert: 5 * n + 1,
            ..Record::default()
        };
        // seconds 1001, 1002, 1004 in one bucket of 5 from 1000; nothing in the second bucket
        let list = [record(1001, 0), record(1002, 1), record(1004, 2)];
        let plan = plan(1000, 1010, 2, 1000).unwrap();
        assert_eq!(
            plan,
            RangePlan {
                start: 1000,
                length: 5,
                buckets: 2
            }
        );
        let answer = from_list(&list, &plan);
        assert_eq!(answer.len(), 16 + 2 * BUCKET_SIZE);
        assert_eq!(answer[0..8], 1000u64.to_le_bytes());
        assert_eq!(answer[8..12], 5u32.to_le_bytes());
        assert_eq!(answer[12..16], 2u32.to_le_bytes());

        let (count, min, max, mean) = bucket_of(&answer, 0);
        assert_eq!(count, 3);
        for r in [&min, &max, &mean] {
            assert_eq!(r.time, 1000, "the bucket's start");
            assert!(is_valid(&r.encode()));
            assert_eq!(r.check, check_of(&r.encode()), "the check is recomputed");
            // last in all three
            assert_eq!(
                (r.limit_kind, r.cannot_grow, r.compactor, r.prior_shutdown),
                (2, 0, 0, 253)
            );
            assert_eq!(r.store_size, 1 << 40);
        }
        // first, last, last
        assert_eq!((min.seq, max.seq, mean.seq), (100, 102, 102));
        assert_eq!(
            (min.head_block, max.head_block, mean.head_block),
            (50, 52, 52)
        );
        assert_eq!(
            (
                min.head_block_time,
                max.head_block_time,
                mean.head_block_time
            ),
            (7000, 7002, 7002)
        );
        assert_eq!(
            (
                min.irreversible_block,
                max.irreversible_block,
                mean.irreversible_block
            ),
            (48, 50, 50)
        );
        // (the first record's worst block number, though its time was the maximum)
        assert_eq!(
            (
                min.worst_block_number,
                max.worst_block_number,
                mean.worst_block_number
            ),
            (50, 52, 52)
        );
        // AND, OR, OR
        assert_eq!(min.flags, flags::NO_IO);
        assert_eq!(
            max.flags,
            flags::FIRST | flags::NO_IO | flags::CLOCK_BACK | flags::NO_CHAIN
        );
        assert_eq!(mean.flags, max.flags);
        // minimum, maximum, mean rounded down
        assert_eq!(
            (min.blocks_applied, max.blocks_applied, mean.blocks_applied),
            (0, 2, 1)
        );
        assert_eq!(
            (min.worst_block_us, max.worst_block_us, mean.worst_block_us),
            (10, 30, 20)
        );
        assert_eq!((min.peers, max.peers, mean.peers), (1, 3, 2));
        assert_eq!(
            (min.op_txn_upsert, max.op_txn_upsert, mean.op_txn_upsert),
            (1, 11, 6)
        ); // 18 / 3
           // sums do not overflow 64 bits
        assert_eq!(
            (
                min.memory_database,
                max.memory_database,
                mean.memory_database
            ),
            (u64::MAX - 2, u64::MAX, u64::MAX - 1)
        );
        // 1, 6, 11 would be 6; here 0 + 1 + 2 = 3 over 3
        assert_eq!(mean.limit_kind, 2);

        let (count, min, max, mean) = bucket_of(&answer, 1);
        assert_eq!(count, 0);
        assert!(
            [min, max, mean].iter().all(|r| *r == Record::default()),
            "three zero records"
        );
        assert!(answer[16 + BUCKET_SIZE..].iter().all(|b| *b == 0));
    }

    #[test]
    fn the_mean_rounds_down_and_the_last_bucket_is_whole() {
        let list: Vec<Record> = (0..10u64)
            .map(|i| Record {
                time: 500 + i,
                requests: [1, 2, 2, 0, 0, 0, 9, 9, 9, 100][i as usize],
                ..Record::default()
            })
            .collect();
        // 500..507 at 3 points: length 3, buckets 3; the last covers 506..509, past `to`
        let plan = plan(500, 507, 3, 1000).unwrap();
        assert_eq!(
            plan,
            RangePlan {
                start: 500,
                length: 3,
                buckets: 3
            }
        );
        let answer = from_list(&list, &plan);
        let (count, min, max, mean) = bucket_of(&answer, 0);
        assert_eq!(
            (count, min.requests, max.requests, mean.requests),
            (3, 1, 2, 1)
        ); // 5 / 3
        let (count, _, max, mean) = bucket_of(&answer, 2);
        assert_eq!((count, max.requests, mean.requests), (3, 9, 9));
        assert_eq!(mean.time, 506);
    }

    #[test]
    fn frames_are_encoded_as_the_format_says() {
        use frame::Segment;
        let r = Record {
            time: 9,
            ..Record::default()
        }
        .encode();
        let one = frame::record(&r);
        assert_eq!((one.len(), one[0]), (385, 1));
        assert_eq!(one[1..], r);
        let back = frame::backfill(&[r, r]);
        assert_eq!(back.len(), 5 + 768);
        assert_eq!(back[..5], [2, 2, 0, 0, 0]);
        assert_eq!(frame::backfill(&[]), [2, 0, 0, 0, 0]);
        assert_eq!(frame::notice("recorder off"), b"\x04recorder off");

        let segments = [
            // read-only, 6400 bytes freed, 90.9 seconds old
            Segment {
                flags: 1,
                freed: 6400,
                vage_ms: 1_000_000 - 90_900,
            },
            // every flag bit above the six is dropped; 63 freed bytes round down to 0; no stamp
            Segment {
                flags: 0xffff_ffc4,
                freed: 63,
                vage_ms: 0,
            },
            // the most a segment can have freed (32 MiB) fits the 26 bits; a stamp ahead of the clock
            Segment {
                flags: 16,
                freed: 32 << 20,
                vage_ms: 1_000_001,
            },
            // older than the field can say
            Segment {
                flags: 8 | 1,
                freed: 64,
                vage_ms: 1,
            },
        ];
        let now_ms = 1_000_000;
        assert_eq!(frame::segment_word(&segments[0]), 1 | 100 << 6);
        assert_eq!(frame::segment_age(&segments[0], now_ms), 90);
        assert_eq!(frame::segment_word(&segments[1]), 4);
        assert_eq!(frame::segment_age(&segments[1], now_ms), 0);
        assert_eq!(frame::segment_word(&segments[2]), 16 | (524_288 << 6));
        assert_eq!(frame::segment_age(&segments[2], now_ms), 0);
        assert_eq!(frame::segment_age(&segments[3], u64::MAX), u32::MAX);
        let bytes = frame::segments(1_800_000_000, now_ms, &segments[..2]);
        assert_eq!(bytes.len(), 9 + 16);
        assert_eq!(bytes[0], 3);
        assert_eq!(bytes[1..5], 1_800_000_000u32.to_le_bytes());
        assert_eq!(bytes[5..9], 2u32.to_le_bytes());
        assert_eq!(bytes[9..13], (1u32 | 100 << 6).to_le_bytes());
        assert_eq!(bytes[13..17], 90u32.to_le_bytes());
        assert_eq!(bytes[17..25], [4, 0, 0, 0, 0, 0, 0, 0]);
    }
}
