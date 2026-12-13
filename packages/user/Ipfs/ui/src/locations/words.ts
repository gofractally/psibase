// The words the locations view says.
import type { Location } from "@/data";

const GB = 2 ** 30;
const MB = 2 ** 20;

export const size = (bytes: number): string => (bytes >= GB ? `${(bytes / GB).toFixed(1)} GB` : bytes >= MB ? `${(bytes / MB).toFixed(bytes >= 10 * MB ? 0 : 1)} MB` : bytes > 0 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : "0");

export const ago = (at: number): string => {
    if (!at) return "never";
    const minutes = Math.round((Date.now() - at) / 60000);
    if (minutes < 2) return "a moment ago";
    if (minutes < 60) return `${minutes} minutes ago`;
    if (minutes < 1440) return `${Math.round(minutes / 60)} hours ago`;
    return `${Math.round(minutes / 1440)} days ago`;
};

export const why = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** The line under a place's name in the list of places. */
export const about = (l: Location): string => {
    if (l.kind === "device") return "kept on this device only";
    if (l.kind === "network") return "on every node · anybody can read it";
    if (l.kind === "ipfs") return "open or keep by id";
    const state = { ok: l.inNetwork ? "a host of Psinet" : "outside Psinet", unreachable: "not answering", "not-verified": "not verified", "needs-approval": "outside Psinet · not allowed yet", "no-keys": "needs your vault keys" }[l.state];
    return [state, l.first && "your first host", l.thisDeviceOnly && "this device only"].filter(Boolean).join(" · ");
};

/** Whether anything can be read from or written to the place now. */
export const usable = (l: Location): boolean => l.state === "ok" && l.kind !== "ipfs";

/** What sending a file there means, for the list of destinations. */
export const destination = (l: Location): string => {
    if (l.kind === "device") return "free · this device only";
    if (l.kind === "network") return `${l.price} · anybody can read it there`;
    if (l.state !== "ok") return about(l);
    return `${l.price} · sealed before it leaves this device`;
};

export const room = (l: Location): number => (l.quotaBytes ? Math.max(0, l.quotaBytes - l.usedBytes) : Infinity);
