// The words the locations view says.
import type { FileRow, Location, NetworkTrust } from "@/data";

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
    if (l.kind === "network") return "kept by the network's nodes";
    if (l.kind === "ipfs") return "open or keep by id";
    const state = { ok: l.inNetwork ? "a host of Psinet" : "outside Psinet", unreachable: "not answering", "not-verified": "not verified", "needs-approval": "outside Psinet · not allowed yet", "no-keys": "needs your vault keys" }[l.state];
    return [state, l.first && "your first host", l.thisDeviceOnly && "this device only"].filter(Boolean).join(" · ");
};

/** Whether anything can be read from or written to the place now. */
export const usable = (l: Location): boolean => l.state === "ok" && l.kind !== "ipfs";

/** What sending a file there means, for the list of destinations. */
export const destination = (l: Location, sealed: boolean): string => {
    if (l.kind === "device") return "free · kept only on this device";
    if (l.state !== "ok") return about(l);
    return `${l.price} · ${sealed ? "sealed" : "not sealed"}`;
};

// WHO CAN READ A FILE is two things, never said as one. WHO THE SOFTWARE SERVES IT TO (`read`, `readers`): a rule
// the place's software keeps. And WHO COULD READ IT ANYWAY (`sealed`): whoever holds bytes that are not encrypted.

/** What the read level and the seal are said of: a file, or the copy about to be made. */
export type Reading = Pick<FileRow, "read" | "readers" | "sealed">;

/** Who the software serves it to, as a label. */
export const served = (f: Reading): string => (f.read === "public" ? "Public" : f.read === "signed-in" ? "Anyone signed in" : f.readers ? `Listed readers (${f.readers})` : "Only you");

/** The same, as a sentence. */
export const servedWords = (f: Reading): string =>
    f.read === "public"
        ? "Served to anyone who asks, signed in or not. You pay for their reads."
        : f.read === "signed-in"
          ? "Served to anyone signed in to the network."
          : f.readers
            ? `Served only to you and the ${f.readers} readers you listed.`
            : "Served only to you.";

/** The short form, for a row. Nothing at "This device". */
export const chip = (f: Reading, at: Location): string => (at.kind === "device" ? "" : `${served(f)} · ${f.sealed ? "sealed" : "not sealed"}`);

/** Sealing is offered for a file served to its owner alone: a shared file is kept not sealed in this first version. */
export const canSeal = (f: Reading, at: Location): boolean => at.kind !== "device" && !f.sealed && f.read === "listed" && f.readers === 0;

const whom = (f: Reading) => (f.read === "signed-in" ? "to anyone signed in" : f.readers ? "only to you and the readers you listed" : "only to you");

/** Who could read an unsealed file kept by the network's nodes. */
const nodePeople = (trust: NetworkTrust) =>
    trust.openToMirror ? "this network lets anyone run a mirror, so assume it can leak" : `${trust.nodes ? `the ${trust.nodes} operators of this network's nodes` : "the people who run this network's nodes"} could read it`;

/** WHO COULD READ IT ANYWAY, in full: for a file's details, and where a place or a way of sharing is chosen. */
export const secrecy = (f: Reading, at: Location, trust: NetworkTrust): string => {
    if (at.kind === "device") return "Kept only on this device.";
    if (f.sealed) return `Encrypted on this device before it left. Only the readers holding the key can open it: not ${at.kind === "host" ? at.title : "the people who run the network's nodes"}.`;
    if (f.read === "public") return "Not encrypted, and public: anyone can read it.";
    const held = at.kind === "host" ? `Not encrypted. ${at.title} could read it; its software serves it ${whom(f)}.` : `Not encrypted. The network's nodes each hold a copy. Their software shows it ${whom(f)}, but ${nodePeople(trust)}.`;
    return `${held} ${canSeal(f, at) ? "Seal it to keep it private." : `In this first version a file shared this way is kept not sealed: ${at.kind === "host" ? "the host guards" : "the nodes guard"} it.`}`;
};

/** What the network's own place says of itself. */
export const networkWords = (l: Location, trust: NetworkTrust): string =>
    `Kept by the nodes of ${l.title}. Who a file is served to follows that file's own setting. A file that is not sealed could be read by ${
        trust.openToMirror ? "whoever runs a node, and this network lets anyone run a mirror: assume it can leak" : trust.nodes ? `the ${trust.nodes} operators of those nodes` : "the people who run those nodes"
    }.`;

export const room = (l: Location): number => (l.quotaBytes ? Math.max(0, l.quotaBytes - l.usedBytes) : Infinity);
