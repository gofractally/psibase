import { accountName, accountNumber } from "@psibase/common-lib";

import { KIND, OUTCOME } from "./plugin";

export type Account = { value: bigint };

export const nameOf = (account: Account): string => accountName(account.value);

export const accountOf = (name: string): Account | null => {
    const value = accountNumber(name.trim());
    return value === 0n ? null : { value };
};

export const sameAccount = (a: Account, b: Account) => a.value === b.value;

export const sameBytes = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((byte, at) => byte === b[at]);

// Mirrors `producers_core::fingerprint_text` (../../core/src/lib.rs); words.test.ts holds its vectors.
const SIGNS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

export const fingerprint = (id: Uint8Array): string => {
    if (id.length < 8) return "";
    let first = 0n;
    for (let at = 0; at < 8; at++) first = (first << 8n) | BigInt(id[at]);
    let signs = "";
    for (let at = 0; at < 12; at++) signs += SIGNS[Number((first >> BigInt(59 - 5 * at)) & 31n)];
    return `${signs.slice(0, 4)}-${signs.slice(4, 8)}-${signs.slice(8)}`;
};

export const placeOf = (id: Uint8Array): string => fingerprint(id).replaceAll("-", "");

export const hasKey = (key: Uint8Array) => key.length > 0;

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const two = (n: number) => String(n).padStart(2, "0");

export const when = (seconds: number): string => {
    const date = new Date(seconds * 1000);
    return `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]} ${date.getUTCFullYear()}, ${two(date.getUTCHours())}:${two(date.getUTCMinutes())} UTC`;
};

export const count = (n: number) => n.toLocaleString("en-US");
export const plural = (n: number, word: string) => `${count(n)} ${word}${n === 1 ? "" : "s"}`;

export const lasting = (seconds: number): string => {
    if (seconds > 0 && seconds % 86400 === 0) return seconds === 86400 ? "24 hours" : plural(seconds / 86400, "day");
    if (seconds > 0 && seconds % 3600 === 0) return plural(seconds / 3600, "hour");
    if (seconds > 0 && seconds % 60 === 0) return plural(seconds / 60, "minute");
    return plural(seconds, "second");
};

export const snapshotWords = (seconds: number) => (seconds === 0 ? "No snapshots" : `A snapshot every ${lasting(seconds)}`);

export const sizeOf = (bytes: number): string => {
    if (bytes >= 1048576 && bytes % 1048576 === 0) return `${count(bytes / 1048576)} MB`;
    if (bytes >= 1024 && bytes % 1024 === 0) return `${count(bytes / 1024)} KB`;
    return plural(bytes, "byte");
};

export const versionOf = (software: readonly number[] | null | undefined): string =>
    !software || software.length !== 3 || software.every((n) => n === 0) ? "" : software.join(".");

export const atLeast = (has: readonly number[], needs: readonly number[]): boolean => {
    for (let at = 0; at < 3; at++) {
        if ((has[at] ?? 0) !== (needs[at] ?? 0)) return (has[at] ?? 0) > (needs[at] ?? 0);
    }
    return true;
};

export const outcomeWords = (outcome: number): string => {
    switch (outcome) {
        case OUTCOME.APPLIED:
            return "made";
        case OUTCOME.REFUSED:
            return "refused";
        case OUTCOME.EXPIRED:
            return "ran out of time";
        case OUTCOME.WITHDRAWN:
            return "taken back";
        case OUTCOME.VOID:
            return "no longer possible";
        default:
            return "ended";
    }
};

export type LimitName = "block" | "calls" | "services" | "events";
export type LimitWords = { name: LimitName; kind: number; member: "bytes" | "depth" | "services" | "events"; setting: "maxBlockSize" | "maxCallDepth" | "maxServices" | "maxUiEvents"; label: string; says: (value: number) => string; unit: string; tip: string };
export const LIMITS: LimitWords[] = [
    { name: "block", kind: KIND.MAX_BLOCK_SIZE, member: "bytes", setting: "maxBlockSize", label: "Largest block", says: sizeOf, unit: "bytes", tip: "No block may be larger. A larger limit lets more through in a busy second and makes every node carry more." },
    { name: "calls", kind: KIND.MAX_CALL_DEPTH, member: "depth", setting: "maxCallDepth", label: "Deepest chain of calls", says: count, unit: "", tip: "How many services may call one another in a row inside one transaction." },
    { name: "services", kind: KIND.MAX_SERVICES, member: "services", setting: "maxServices", label: "Most services in one transaction", says: count, unit: "", tip: "A transaction that calls more services is refused." },
    { name: "events", kind: KIND.MAX_UI_EVENTS, member: "events", setting: "maxUiEvents", label: "Most live-update events in one block", says: count, unit: "", tip: "Events are how open pages hear of a change without asking again." },
];

type Failure = { code?: string; message?: unknown };

// Mirrors `failure` of rust/psibase_client_plugin/src/lib.rs: a failure that has a kind travels as `kind: text`.
const KIND_FIRST = /^[a-z]+(?:-[a-z]+)*: /;

export const why = (error: unknown): string => {
    const code = (error as Failure | null)?.code;
    if (code === "no-method" || code === "bad-arguments") return "this page and the app do not fit together; load the page again";
    const text = error instanceof Error ? error.message : typeof error === "object" && error && "message" in error ? String((error as Failure).message) : String(error ?? "");
    return (text.replace(KIND_FIRST, "") || "that did not work").replace(/[.\s]+$/, "");
};

// Safety: after a timeout (the host's code, or the plugin library's own "timed out"), an ended session or a plugin that stopped, it is unknown whether the send was done.
export const nothingChanged = (error: unknown): boolean => {
    const { code, message } = (error ?? {}) as Failure;
    return code !== "timeout" && code !== "session-ended" && code !== "unavailable" && message !== "timed out";
};

export const refusalWords = (reason: string): string => reason.replace(KIND_FIRST, "").replace(/^not authorized:\s*/i, "");
