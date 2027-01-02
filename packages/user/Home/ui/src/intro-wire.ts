// What goes between the dock and a provider's introducer (the node-local service `x-intro`,
// packages/local/XIntro), as the dock's own code has it: the caps, the kinds, the shapes. The records themselves,
// packed and unpacked by psio's JS, are in ./intro-codec.ts, which the dock loads when it first connects.

/** `LocalService::maxIntroBlob`: the most bytes of a blob. */
export const MAX_BLOB = 4096;
/** `LocalService::maxIntroApps`. */
export const MAX_LABELS = 16;

/**
 * `LocalService::IntroStatus`, by its number. ("frozen", 6: the owner of the socket's account froze it, and it sends
 * nothing. The node asks that at each `send`, so a socket opened before the freeze is answered so too.)
 */
export const STATUS = ["accepted", "not-present", "too-large", "rate", "invalid", "no-instance", "frozen"] as const;
export type Status = (typeof STATUS)[number] | "unknown";

/**
 * What a blob is, in the DOCKS' own words (the node passes the number on and reads nothing into it):
 * an app's blob; "are you there for this app?" (its bytes: the asker's own number for the question); "yes"
 * (the same bytes back). The last two are asked and answered by the docks and never reach an app's page.
 */
export const KIND = { blob: 0, ask: 1, here: 2 } as const;

export type Request = {
    /** The whole set of app labels this socket is present for, from now. */
    present?: string[];
    /** `instance`: the one connection of (`to`, `app`) it is for; none: all of them. */
    send?: { id: number; to: string; app: string; kind: number; data: Uint8Array; instance?: string };
};

/**
 * AN INSTANCE is one connection to the introducer (a browser profile's dock, an installed app, a terminal): the
 * node gives it an id when the socket opens (`IntroHello::instance`), new each time, and says with every delivery
 * which instance sent it. Here: its 64 bits as 16 hex digits. A routing label, not a key.
 */
export const INSTANCE = /^[0-9a-f]{16}$/;
export const isInstance = (id: unknown): id is string => typeof id === "string" && INSTANCE.test(id) && id !== "0000000000000000";

export type Message =
    | { type: "hello"; account: string; instance: string }
    | { type: "result"; id: number; status: Status }
    | { type: "delivery"; from: string; app: string; kind: number; data: Uint8Array; /** The sender's, by the node's word. */ instance: string };

/** The packed records (./intro-codec.ts). */
export interface IntroCodec {
    /** The packed IntroRequest. Throws on a name that is no account's. */
    pack(request: Request): Uint8Array;
    /** One packed IntroMessage. Throws on bytes that are not one. */
    unpack(data: ArrayBuffer | Uint8Array): Message | Promise<Message>;
}
