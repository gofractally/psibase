// WHAT THE RELAY APP'S PAGE OF ONE NETWORK AND THE "WHICH NETWORK IS
// THIS" WINDOW OF ANOTHER SAY TO EACH OTHER. Both sides use this file.
//
// To connect a network here, this network's relay needs that network's
// own word of who its block producers are, with its proof, and its name
// the same way. Only that network can export them, so its relay app's
// window is opened (./offer.html there) and asked. Each side posts only
// to the other's exact origin and reads only what came from it; the
// browser, not the message, says where a message is from. What is
// answered is public, and advice until this network's relay has checked
// it. BYTES STAY BYTES between the pages.

const ID = /^[a-f0-9]{24}$/;
/** The most of what a network says of itself (relay takes at most 32 KiB of each). */
const MOST = 32 * 1024;

/** Asking page to window, repeated until answered: "which network are you?" */
export type Which = { relay: 1; type: "which"; id: string };
/**
 * Window to asking page: its claim with its proof; its name with its proof (no bytes: it can prove none yet); and
 * its picture as its own branding host serves it (no bytes: none). The picture is shown only if it hashes to what
 * the name's proof says.
 */
export type Offer = { relay: 1; type: "offered"; id: string; claim: Uint8Array; name: Uint8Array; logo: Uint8Array };
/** Window to asking page: it could not say (its relay app's sentence). */
export type Failed = { relay: 1; type: "failed"; id: string; why: string };
export type Message = Which | Offer | Failed;

const keys = (value: object, ...names: string[]) => Object.keys(value).length === names.length && names.every((name) => name in value);
const bytes = (v: unknown, least: number): v is Uint8Array => v instanceof Uint8Array && v.length >= least && v.length <= MOST;

/** A message of exactly one of the shapes; null for anything else. */
export const readMessage = (data: unknown): Message | null => {
    if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
    const m = data as Record<string, unknown>;
    if (m.relay !== 1 || typeof m.id !== "string" || !ID.test(m.id)) return null;
    switch (m.type) {
        case "which":
            return keys(m, "relay", "type", "id") ? { relay: 1, type: "which", id: m.id } : null;
        case "offered":
            return keys(m, "relay", "type", "id", "claim", "name", "logo") && bytes(m.claim, 1) && bytes(m.name, 0) && bytes(m.logo, 0) ? { relay: 1, type: "offered", id: m.id, claim: m.claim, name: m.name, logo: m.logo } : null;
        case "failed":
            return keys(m, "relay", "type", "id", "why") && typeof m.why === "string" && m.why.length <= 300 ? { relay: 1, type: "failed", id: m.id, why: m.why } : null;
        default:
            return null;
    }
};

export const newId = (random: (b: Uint8Array) => Uint8Array = (b) => crypto.getRandomValues(b)): string => Array.from(random(new Uint8Array(12)), (b) => b.toString(16).padStart(2, "0")).join("");

/** The window's address on the network at `address`, and its origin. */
export const offerOrigin = (address: string) => `https://relay.${address}`;
export const offerAddress = (address: string) => `${offerOrigin(address)}/offer.html`;

/**
 * WHO MAY ASK THE WINDOW, by the origin the browser names: another
 * network's relay app's page, or that network's home page (the dock),
 * which opens the window for a framed page and passes its messages on.
 */
export const askerOf = (origin: string): { network: string; through: "relay" | "home" } | null => {
    const found = /^https:\/\/(relay|home)\.([a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?(:[0-9]{1,5})?)$/.exec(origin);
    return found ? { network: found[2], through: found[1] as "relay" | "home" } : null;
};

/** The dock's own first message to a window it opened for an app: which app of its network asks. */
export const dockFrom = (data: unknown): string | null => {
    if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
    const m = data as Record<string, unknown>;
    return m.dock === 1 && m.type === "from" && typeof m.app === "string" && /^[a-z][a-z0-9-]{0,17}$/.test(m.app) && Object.keys(m).length === 3 ? m.app : null;
};

/** BYTES AT THE PLUGIN'S DOOR: a page's call is carried as JSON text, where bytes are one hex string. Nothing else uses hex. */
export const toPlugin = (b: Uint8Array): string => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
export const fromPlugin = (carried: string | ArrayLike<number>): Uint8Array =>
    typeof carried === "string" ? Uint8Array.from(carried.match(/[0-9a-fA-F]{2}/g) ?? [], (pair) => parseInt(pair, 16)) : Uint8Array.from(carried);
