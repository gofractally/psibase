// THE LIVE HEALTH STREAM, as the admin pages keep it (gofractally/psibase#2396).
//
// `/native/admin/health/stream` on the admin host is a WebSocket the node
// writes to: first the records of the last five minutes, then the store's
// segments, a notice if there is one, and from then on one record a second
// (src/health/record.ts reads the bytes). This module opens it, keeps the
// last minutes in memory, and opens it again when it is lost:
//
//   a frame arrives          the wait before the next attempt goes back to 1 s
//   the connection is lost   again after 1 s, 2 s, 4 s, … at most 30 s
//   closed 1008 "too slow"   the same, and the page says why: the node does
//                            not wait for a page that does not keep up
//
// Nothing is sent to the node: it ignores what a client sends.
//
// Nothing here reads `window`: the page gives the socket and the timers
// (src/health/use-health.ts), a test gives its own
// (test/health-stream.test.mjs).
import { FLAG, type HealthRecord, type Segment, decodeFrame } from "./record.ts";

/** What this module needs of a WebSocket. */
export interface SocketLike {
    binaryType: string;
    onopen: ((event: unknown) => void) | null;
    onmessage: ((event: { data: unknown }) => void) | null;
    onclose: ((event: { code: number; reason: string }) => void) | null;
    onerror: ((event: unknown) => void) | null;
    close: () => void;
}

export type StreamStatus =
    /** Opening, for the first time or again. */
    | "connecting"
    /** Open; frames arrive. */
    | "live"
    /** Lost; another attempt is due. */
    | "lost"
    /** The node closed it: this page did not keep up. Another attempt is due. */
    | "too-slow"
    /** Stopped by the page. */
    | "stopped";

export interface SegmentsSeen {
    /** The node's time when it sent them, unix seconds. */
    time: number;
    segments: Segment[];
}

export interface StreamState {
    status: StreamStatus;
    /** The records held, oldest first, one per second at most. */
    records: HealthRecord[];
    /** The segments as last sent. */
    segments?: SegmentsSeen;
    /** The node's notice in force: "recorder off", or "write error: …". */
    notice?: string;
    /** Whether anything has arrived since the page opened the stream first. */
    everLive: boolean;
    /** When the next attempt is due (ms), while lost. */
    retryAt?: number;
    /** Frames that were not understood, and records whose check was wrong. */
    dropped: number;
}

export interface StreamOptions {
    /** Opens the socket. */
    open: () => SocketLike;
    /** Called after every change of the state. */
    onChange?: () => void;
    /** How many seconds of records are kept. */
    keepSeconds?: number;
    now?: () => number;
    setTimer?: (run: () => void, ms: number) => unknown;
    clearTimer?: (timer: unknown) => void;
}

export const RECORDER_OFF = "recorder off";
const FIRST_WAIT = 1000;
const LONGEST_WAIT = 30000;

const bytesOf = (data: unknown): Uint8Array | undefined => {
    if (data instanceof ArrayBuffer) return new Uint8Array(data);
    if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    return undefined;
};

/**
 * Puts a record among those held: by its time, in place of one of the same
 * second. A record that says the clock went back replaces everything at or
 * after its time, as it does in the node's ring.
 */
export const withRecord = (held: HealthRecord[], record: HealthRecord): HealthRecord[] => {
    const last = held[held.length - 1];
    if (!last || record.time > last.time) return [...held, record];
    if (record.flags & FLAG.clockBack) return [...held.filter((r) => r.time < record.time), record];
    const at = held.findIndex((r) => r.time >= record.time);
    const out = held.slice();
    if (held[at].time === record.time) out[at] = record;
    else out.splice(at, 0, record);
    return out;
};

export const healthStream = ({
    open,
    onChange = () => undefined,
    keepSeconds = 600,
    now = () => Date.now(),
    setTimer = (run, ms) => setTimeout(run, ms),
    clearTimer = (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
}: StreamOptions) => {
    let state: StreamState = { status: "stopped", records: [], everLive: false, dropped: 0 };
    let socket: SocketLike | undefined;
    let timer: unknown;
    let wait = FIRST_WAIT;
    let running = false;

    const set = (change: Partial<StreamState>) => {
        state = { ...state, ...change };
        onChange();
    };

    const trimmed = (records: HealthRecord[]) => {
        const newest = records[records.length - 1];
        if (!newest) return records;
        const from = newest.time - keepSeconds;
        return records[0].time > from ? records : records.filter((r) => r.time > from);
    };

    const take = (data: unknown) => {
        const bytes = bytesOf(data);
        if (!bytes || bytes.length === 0) return set({ dropped: state.dropped + 1 });
        const frame = decodeFrame(bytes);
        // Something arrived: the next loss is a first loss.
        wait = FIRST_WAIT;
        switch (frame.type) {
            case "backfill": {
                let records = state.records;
                for (const record of frame.records) records = withRecord(records, record);
                return set({
                    status: "live",
                    everLive: true,
                    records: trimmed(records),
                    dropped: state.dropped + frame.skipped,
                });
            }
            case "record": {
                if (!frame.record) return set({ dropped: state.dropped + 1 });
                return set({
                    status: "live",
                    everLive: true,
                    records: trimmed(withRecord(state.records, frame.record)),
                    // "recorder off" is said once, when the record is turned
                    // off or to one who connects while it is; the records go
                    // on all the same, and it is not held past the next one.
                    // (A write error is not ended by a record either way.)
                    notice: state.notice === RECORDER_OFF ? undefined : state.notice,
                });
            }
            case "segments":
                return set({ status: "live", everLive: true, segments: { time: frame.time, segments: frame.segments } });
            case "notice":
                return set({ status: "live", everLive: true, notice: frame.text });
            default:
                return set({ dropped: state.dropped + 1 });
        }
    };

    const connect = () => {
        timer = undefined;
        if (!running) return;
        let mine: SocketLike;
        try {
            mine = open();
        } catch {
            return lost("lost");
        }
        socket = mine;
        mine.binaryType = "arraybuffer";
        // A notice holds for the connection it came on: the node says it
        // again to one who connects while it still holds.
        set({ status: "connecting", retryAt: undefined, notice: undefined });
        mine.onopen = () => {
            if (socket === mine) set({ status: "live" });
        };
        mine.onmessage = (event) => {
            if (socket === mine) take(event.data);
        };
        mine.onerror = () => undefined;
        mine.onclose = (event) => {
            if (socket !== mine) return;
            socket = undefined;
            lost(event.code === 1008 && event.reason === "too slow" ? "too-slow" : "lost");
        };
    };

    const lost = (status: "lost" | "too-slow") => {
        if (!running) return;
        const after = wait;
        wait = Math.min(wait * 2, LONGEST_WAIT);
        timer = setTimer(connect, after);
        set({ status, retryAt: now() + after });
    };

    return {
        state: () => state,
        /** Opens the stream; it is opened again whenever it is lost, until `stop`. */
        start: () => {
            if (running) return;
            running = true;
            wait = FIRST_WAIT;
            connect();
        },
        /** Closes it. What was received is kept. */
        stop: () => {
            running = false;
            if (timer !== undefined) clearTimer(timer);
            timer = undefined;
            const mine = socket;
            socket = undefined;
            mine?.close();
            set({ status: "stopped", retryAt: undefined });
        },
    };
};

export type HealthStream = ReturnType<typeof healthStream>;
