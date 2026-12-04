// WHAT THE NODE SAYS OF ITS RECORD AND ITS STORE, read each time the health
// page opens (gofractally/psibase#2396, #2400): `GET /native/admin/health/info`.
//
// The page takes from it, and from nowhere else where the node gives it:
// how many records the ring holds (which decides how far back the page can
// look, and so which times it offers), whether a record is kept at all (and
// if not, whether one could be: the node's span), the size of a segment, and
// the two lines of the compactor. None of them is a constant of this page: a test
// network keeps a day, the thresholds are a setting of the store.
//
//   200, version 1, records of 384 bytes   the node's word
//   200, another version or record size    this page cannot read that record: it says so and reads nothing
//   404 (a node without the route),
//   503 (no store was open at its start)   the sizes are assumed, and said to be
//
// Nothing here asks or draws anything (test/health-info.test.mjs).
import { z } from "zod";

import { u64, understood } from "../lib/node-answers.ts";
import { RECORD_SIZE } from "./record.ts";
import { ASSUMED, type StoreRules, rulesOf } from "./store-rules.ts";

export const INFO_ROUTE = "/native/admin/health/info";
/** The record version this page reads. */
export const VERSION = 1;
/** ASSUMED where the node does not say: the ring of format version 1, seven days of seconds. */
export const ASSUMED_CAPACITY = 604800;

const Info = z.object({
    version: z.number(),
    recordSize: z.number(),
    capacity: u64,
    segmentSize: u64,
    compactThreshold: u64,
    compactThresholdPinned: u64,
    enabled: z.boolean(),
    // Given only where it is not the capacity: the recorder was turned off on a node whose span is not 0.
    span: u64.optional(),
});

export type HealthInfo =
    /** A record this page does not know how to read. */
    | { known: false; version: number; recordSize: number }
    | {
          known: true;
          /** Records the ring holds: seconds the page can look back. */
          capacity: number;
          rules: StoreRules;
          /**
           * Whether the record is on. Off: there is no file (the capacity is
           * 0), a range has nothing in it, and the stream still sends a
           * record a second.
           */
          enabled: boolean;
          /** The node's span: the seconds of records it keeps, or would keep if the recorder were turned on; 0: it is set to keep none. */
          span: number;
          /** Not the node's word: `why` it gave none. */
          assumed: boolean;
          why?: string;
      };

/** What holds where the node gives no word: `why` says which case it is. */
export const assumedInfo = (why: string): HealthInfo => ({ known: true, capacity: ASSUMED_CAPACITY, rules: ASSUMED, assumed: true, enabled: true, span: ASSUMED_CAPACITY, why });

/** The node's answer (the parsed JSON of a 200). */
export const infoOf = (answer: unknown): HealthInfo => {
    const info = understood(INFO_ROUTE, Info, answer);
    if (info.version !== VERSION || info.recordSize !== RECORD_SIZE) return { known: false, version: info.version, recordSize: info.recordSize };
    return { known: true, capacity: info.capacity, rules: rulesOf(info), assumed: false, enabled: info.enabled, span: info.span ?? info.capacity };
};

/**
 * The record's state: `on`; `off`, the recorder was turned off and turning
 * it on makes a ring of the span; `none`, the node's span is 0 and it keeps
 * no record whatever the recorder's setting.
 */
export const recordState = (info: { enabled: boolean; span: number }): "on" | "off" | "none" => (info.enabled ? "on" : info.span > 0 ? "off" : "none");

// ------------------------------------------------- the times the page offers

export interface TimeChoice {
    key: string;
    label: string;
    /** Seconds; nothing: the live stream's five minutes. */
    span: number | undefined;
}

/** Seconds of the live view: what a backfill of the stream covers. */
const LIVE_SECONDS = 300;
const LIVE: TimeChoice = { key: "5m", label: "5 minutes", span: undefined };
const RANGES: TimeChoice[] = [
    { key: "1h", label: "1 hour", span: 3600 },
    { key: "24h", label: "24 hours", span: 86400 },
    { key: "7d", label: "7 days", span: 604800 },
    { key: "30d", label: "30 days", span: 2592000 },
];

/**
 * Seconds the live view shows: five minutes, or what the ring holds where
 * that is less. Where no record is kept (`kept` false) the view is filled
 * by the stream alone while the page is open, and the capacity says nothing.
 */
export const liveSeconds = (capacity: number, kept = true): number => (kept ? Math.min(LIVE_SECONDS, capacity) : LIVE_SECONDS);

/**
 * The times offered for a ring of `capacity` records, one a second: the live
 * view (five minutes, or the ring's whole reach where it is shorter, named
 * for it), and each longer one the ring holds whole. Where no record is kept
 * there is nothing to ask a range of: the live view alone.
 */
export const timeChoices = (capacity: number, kept = true): TimeChoice[] => {
    if (!kept) return [LIVE];
    return [capacity < LIVE_SECONDS ? { ...LIVE, label: reach(capacity) } : LIVE, ...RANGES.filter((choice) => choice.span! <= capacity)];
};

/** How far back a ring of `capacity` seconds goes, in words. */
export function reach(capacity: number): string {
    const say = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
    if (capacity % 86400 === 0) return say(capacity / 86400, "day", "days");
    if (capacity >= 7200 && capacity % 3600 === 0) return say(capacity / 3600, "hour", "hours");
    if (capacity >= 86400) return `${(capacity / 86400).toFixed(1)} days`;
    if (capacity >= 3600) return `${(capacity / 3600).toFixed(1)} hours`;
    if (capacity >= 120) return say(Math.floor(capacity / 60), "minute", "minutes");
    return say(capacity, "second", "seconds");
}
