// THE NODE'S HEALTH RECORD, as the admin pages read it
// (gofractally/psibase#2396; the format is doc/node-files/health-ring.md,
// version 1: one record of 384 bytes a second, little-endian).
//
// The same record arrives three ways: live, one a second, on the stream; as
// the stream's first frame, the last five minutes; and reduced, as the
// minimum, maximum and mean of each interval of a range. This module turns
// those bytes into numbers and nothing else: it talks to nobody and holds
// nothing, so that the tests can read the format's example files with it
// (test/health-record.test.mjs).

export const RECORD_SIZE = 384;

/** How a field is reduced over an interval of a range (the format's own names). */
export type Reduction = "Time" | "FirstLast" | "Flags" | "Check" | "Stat" | "Last" | "Zero";

export interface Field {
    name: string;
    offset: number;
    size: 1 | 2 | 4 | 8;
    reduce: Reduction;
}

const f = (name: string, offset: number, size: 1 | 2 | 4 | 8, reduce: Reduction = "Stat"): Field => ({
    name,
    offset,
    size,
    reduce,
});

/** The 25 kinds of store operation, in the record's order (offsets 256 to 355). */
export const OPERATION_KINDS = [
    "op_cursor_get",
    "op_cursor_find",
    "op_cursor_lower_bound",
    "op_cursor_upper_bound",
    "op_cursor_seek",
    "op_cursor_next",
    "op_cursor_prev",
    "op_cursor_value",
    "op_cursor_value_size",
    "op_cursor_count_keys",
    "op_cursor_key_info",
    "op_txn_get",
    "op_txn_lower_bound",
    "op_txn_upper_bound",
    "op_txn_insert",
    "op_txn_update",
    "op_txn_upsert",
    "op_txn_upsert_sorted",
    "op_txn_remove",
    "op_txn_remove_range_any",
    "op_txn_remove_range_counted",
    "op_tree_upsert",
    "op_tree_remove",
    "op_tree_remove_range_any",
    "op_tree_remove_range_counted",
] as const;
export type OperationKind = (typeof OPERATION_KINDS)[number];

/** Every field of the record, with the names the format's example files use. */
export const LAYOUT: readonly Field[] = [
    f("time", 0, 8, "Time"),
    f("seq", 8, 4, "FirstLast"),
    f("flags", 12, 2, "Flags"),
    f("check", 14, 2, "Check"),
    f("head_block", 16, 4, "FirstLast"),
    f("blocks_applied", 20, 4),
    f("transactions_applied", 24, 4),
    f("head_block_time", 28, 4, "FirstLast"),
    f("worst_block_us", 32, 4),
    f("worst_block_number", 36, 4, "FirstLast"),
    f("largest_block_bytes", 40, 4),
    f("irreversible_block", 44, 4, "FirstLast"),
    f("peers", 48, 2),
    f("http_connections", 50, 2),
    f("websockets", 52, 4),
    f("requests", 56, 4),
    f("request_time_us", 60, 4),
    f("memory_database", 64, 8),
    f("memory_code", 72, 8),
    f("memory_data", 80, 8),
    f("memory_wasm_memory", 88, 8),
    f("memory_wasm_code", 96, 8),
    f("memory_unclassified", 104, 8),
    f("cpu_user_us", 112, 4),
    f("cpu_system_us", 116, 4),
    f("threads", 120, 2),
    f("zero_122", 122, 2, "Zero"),
    f("major_page_faults", 124, 4),
    f("volume_size", 128, 8),
    f("volume_free", 136, 8),
    f("read_bytes", 144, 4),
    f("written_bytes", 148, 4),
    f("machine_memory_mib", 152, 4),
    f("machine_memory_free_mib", 156, 4),
    f("load_x100", 160, 2),
    f("cpus", 162, 2),
    f("zero_164", 164, 4, "Zero"),
    f("store_size", 168, 8),
    f("store_limit", 176, 8),
    f("limit_kind", 184, 1, "Last"),
    f("cannot_grow", 185, 1, "Last"),
    f("compactor", 186, 1, "Last"),
    f("prior_shutdown", 187, 1, "Last"),
    f("sessions", 188, 2),
    f("recycled_queue", 190, 2),
    f("segments", 192, 4),
    f("segments_free", 196, 4),
    f("segments_active", 200, 4),
    f("segments_read_only", 204, 4),
    f("segments_pending", 208, 4),
    f("segments_queued", 212, 4),
    f("segments_pinned", 216, 4),
    f("segments_compactable", 220, 4),
    f("reclaimable", 224, 8),
    f("oldest_reader_lag", 232, 4),
    f("compactor_heartbeat_age_ms", 236, 4),
    f("store_written", 240, 4),
    f("mlock_failures", 244, 2),
    f("control_block_zones", 246, 2),
    f("cache_difficulty", 248, 4),
    f("store_compacted", 252, 4),
    ...OPERATION_KINDS.map((name, i) => f(name, 256 + 4 * i, 4)),
];

export type FieldName =
    | "time"
    | "seq"
    | "flags"
    | "check"
    | "head_block"
    | "blocks_applied"
    | "transactions_applied"
    | "head_block_time"
    | "worst_block_us"
    | "worst_block_number"
    | "largest_block_bytes"
    | "irreversible_block"
    | "peers"
    | "http_connections"
    | "websockets"
    | "requests"
    | "request_time_us"
    | "memory_database"
    | "memory_code"
    | "memory_data"
    | "memory_wasm_memory"
    | "memory_wasm_code"
    | "memory_unclassified"
    | "cpu_user_us"
    | "cpu_system_us"
    | "threads"
    | "zero_122"
    | "major_page_faults"
    | "volume_size"
    | "volume_free"
    | "read_bytes"
    | "written_bytes"
    | "machine_memory_mib"
    | "machine_memory_free_mib"
    | "load_x100"
    | "cpus"
    | "zero_164"
    | "store_size"
    | "store_limit"
    | "limit_kind"
    | "cannot_grow"
    | "compactor"
    | "prior_shutdown"
    | "sessions"
    | "recycled_queue"
    | "segments"
    | "segments_free"
    | "segments_active"
    | "segments_read_only"
    | "segments_pending"
    | "segments_queued"
    | "segments_pinned"
    | "segments_compactable"
    | "reclaimable"
    | "oldest_reader_lag"
    | "compactor_heartbeat_age_ms"
    | "store_written"
    | "mlock_failures"
    | "control_block_zones"
    | "cache_difficulty"
    | "store_compacted"
    | OperationKind;

/**
 * A record's fields as numbers. The eight-byte ones (a time, byte counts) are
 * read as JavaScript numbers: exact up to 2^53, which is 8 PiB.
 */
export type HealthRecord = Record<FieldName, number>;

/** The record's flags (offset 12). */
export const FLAG = {
    /** The first record after the node (the sampler) started. */
    first: 1 << 0,
    /** The clock went back before this record, or the same second came twice. */
    clockBack: 1 << 1,
    /** The node has no chain yet. */
    noChain: 1 << 2,
    /** The six memory figures could not be measured: they are 0. */
    noMemory: 1 << 3,
    /** The process's read and written bytes are not available: both are 0. */
    noDiskIo: 1 << 4,
    /** A machine figure could not be read; the ones that could not are 0. */
    noMachine: 1 << 5,
    /** The store's figures are not available: offsets 168 to 355 are 0. */
    noStore: 1 << 6,
    /** The record was interrupted before this record: the recorder was turned off or on, or the sampler rested. */
    recorderWasOff: 1 << 7,
} as const;

const view = (bytes: Uint8Array) => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

const read = (v: DataView, at: number, size: number): number => {
    switch (size) {
        case 1:
            return v.getUint8(at);
        case 2:
            return v.getUint16(at, true);
        case 4:
            return v.getUint32(at, true);
        default:
            return v.getUint32(at, true) + v.getUint32(at + 4, true) * 4294967296;
    }
};

/**
 * The check of a record: the sum of its other 382 bytes (0 to 13 and 16 to
 * 383), each an unsigned byte, modulo 65536.
 */
export const checkOf = (bytes: Uint8Array, at = 0): number => {
    let sum = 0;
    for (let i = 0; i < RECORD_SIZE; ++i) if (i !== 14 && i !== 15) sum += bytes[at + i];
    return sum % 65536;
};

/** The fields of the 384 bytes at `at`, whatever they hold. */
export const fieldsOf = (bytes: Uint8Array, at = 0): HealthRecord => {
    if (at < 0 || at + RECORD_SIZE > bytes.length) throw new Error("a health record is 384 bytes");
    const v = view(bytes);
    const out = {} as HealthRecord;
    for (const field of LAYOUT) out[field.name as FieldName] = read(v, at + field.offset, field.size);
    return out;
};

/**
 * The record in the 384 bytes at `at`, or nothing where they hold none: an
 * empty slot (time 0) or a wrong check (a torn write, or not a record).
 */
export const decodeRecord = (bytes: Uint8Array, at = 0): HealthRecord | undefined => {
    const fields = fieldsOf(bytes, at);
    if (fields.time === 0 || fields.check !== checkOf(bytes, at)) return undefined;
    return fields;
};

// ------------------------------------------------------------- the stream

/** A segment's state bits, as the stream's type 3 gives them. */
export const SEGMENT = {
    readOnly: 1,
    pinned: 2,
    active: 4,
    pending: 8,
    free: 16,
    queued: 32,
} as const;

export interface Segment {
    /** The state bits (`SEGMENT`). */
    flags: number;
    /** Bytes freed in it, to the 64 bytes below. */
    freed: number;
    /** Whole seconds since it was last stamped; 0 where the store has no stamp. */
    age: number;
}

export type Frame =
    | { type: "record"; record: HealthRecord | undefined }
    | { type: "backfill"; records: HealthRecord[]; skipped: number }
    | { type: "segments"; time: number; segments: Segment[] }
    | { type: "notice"; text: string }
    | { type: "unknown"; code: number | undefined };

/**
 * One binary message of `/native/admin/health/stream`. A message that is cut
 * short or of a type this page does not know is `unknown`, never an error:
 * the stream goes on.
 */
export const decodeFrame = (message: Uint8Array): Frame => {
    const code = message[0];
    const body = message.subarray(1);
    const v = view(body);
    switch (code) {
        case 1:
            if (body.length !== RECORD_SIZE) return { type: "unknown", code };
            return { type: "record", record: decodeRecord(body) };
        case 2: {
            if (body.length < 4) return { type: "unknown", code };
            const count = v.getUint32(0, true);
            if (body.length !== 4 + count * RECORD_SIZE) return { type: "unknown", code };
            const records: HealthRecord[] = [];
            for (let i = 0; i < count; ++i) {
                const record = decodeRecord(body, 4 + i * RECORD_SIZE);
                if (record) records.push(record);
            }
            return { type: "backfill", records, skipped: count - records.length };
        }
        case 3: {
            if (body.length < 8) return { type: "unknown", code };
            const count = v.getUint32(4, true);
            if (body.length !== 8 + count * 8) return { type: "unknown", code };
            const segments: Segment[] = [];
            for (let i = 0; i < count; ++i) {
                const word = v.getUint32(8 + i * 8, true);
                segments.push({
                    flags: word & 63,
                    freed: Math.floor(word / 64) * 64,
                    age: v.getUint32(12 + i * 8, true),
                });
            }
            return { type: "segments", time: v.getUint32(0, true), segments };
        }
        case 4:
            return { type: "notice", text: new TextDecoder().decode(body) };
        default:
            return { type: "unknown", code };
    }
};

// --------------------------------------------------------------- a range

export const BUCKET_SIZE = 8 + 3 * RECORD_SIZE;

export interface Bucket {
    /** The first second the bucket covers. */
    start: number;
    /** Records present in it; 0: the three records are absent. */
    count: number;
    min?: HealthRecord;
    max?: HealthRecord;
    mean?: HealthRecord;
}

export interface Range {
    /** The first bucket's start (the `from` asked for, clipped to the ring). */
    start: number;
    /** Seconds each bucket covers. */
    bucketSeconds: number;
    buckets: Bucket[];
}

/** The answer of `GET /native/admin/health/range`. */
export const decodeRange = (answer: Uint8Array): Range => {
    if (answer.length < 16) throw new Error("the range's answer is cut short");
    const v = view(answer);
    const start = read(v, 0, 8);
    const bucketSeconds = v.getUint32(8, true);
    const count = v.getUint32(12, true);
    if (answer.length !== 16 + count * BUCKET_SIZE) throw new Error("the range's answer is not the length it says");
    const buckets: Bucket[] = [];
    for (let i = 0; i < count; ++i) {
        const at = 16 + i * BUCKET_SIZE;
        const records = v.getUint32(at, true);
        const bucket: Bucket = { start: start + i * bucketSeconds, count: records };
        if (records > 0) {
            // The node recomputes each one's check; one that is wrong is not shown.
            bucket.min = decodeRecord(answer, at + 8);
            bucket.max = decodeRecord(answer, at + 8 + RECORD_SIZE);
            bucket.mean = decodeRecord(answer, at + 8 + 2 * RECORD_SIZE);
            if (!bucket.min || !bucket.max || !bucket.mean) bucket.count = 0;
        }
        buckets.push(bucket);
    }
    return { start, bucketSeconds, buckets };
};

/** The address of a range: the three parameters, each once, digits only. */
export const rangePath = (from: number, to: number, points: number) =>
    `/native/admin/health/range?from=${Math.floor(from)}&to=${Math.floor(to)}&points=${Math.floor(points)}`;
