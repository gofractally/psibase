// THE SERVERS THAT HELP TWO DEVICES REACH EACH OTHER (STUN and TURN), AS THE PERSON SET THEM.
//
// Owner, 2026-12-12: "users should be able to configure/enable public/third-party stun/turn so they are not
// locked in". A direct connection (a call, a direct message, a swarm) is made between two devices; where they
// cannot reach each other, a server helps. There are two sources, and the dock merges them for every app that
// asks (`dock.peer.iceServers()`, the one function; peer.ts, op "ice"):
//
//   1. THE PERSON'S HOST (its `/v1/ice` door: not there yet; main.ts `hostIce`, common-lib `ICE_SERVERS_LIVE`);
//   2. THE PERSON'S OWN LIST: what this file is about. One of the account's settings (desk.ts `HomeSettings`,
//      `relays`), so it is kept as every setting is: the sealed file in the account's own files.
//
// THE DEFAULT IS EMPTY AND OFF. No server is preset, suggested or contacted unasked: the person types or pastes
// one. Nothing is sent to a server when it is added: only a call that uses it, or the person's press on "Test".
//
// WHAT A SERVER LEARNS (the words the Settings panel says, `WHAT_IT_MEANS`): a STUN server learns the address
// the person's device is seen at. A TURN relay sees the addresses of the two sides and how much passes, never
// what is said: that is sealed between the two devices.
//
// This file imports nothing of the browser: every function here is pure.

/** One server the person added. */
export interface RelayServer {
    /** `stun:host[:port]`, `turn:host[:port][?transport=udp|tcp]` or `turns:…`, as `parseRelayUrl` writes it. */
    url: string;
    /** A relay's (TURN's) username and password, as the person was given them. Both "" for STUN. */
    username: string;
    credential: string;
    /** The person's switch: an entry that is off is kept and handed to nobody. */
    on: boolean;
}
export interface Relays {
    servers: RelayServer[];
    /** Which is tried first where both the host and the person's own list have servers. */
    first: "host" | "own";
    /** "Relay only": the person's address is never shown to the other side; a connection goes through a relay or is not made. */
    relayOnly: boolean;
}
export const RELAYS_DEFAULT: Relays = { servers: [], first: "host", relayOnly: false };
/** The most servers the person keeps, and the most characters of each part. */
export const MAX_RELAYS = 8;
export const MAX_RELAY_URL = 255;
export const MAX_RELAY_SECRET = 256;

export const WHAT_IT_MEANS = "A STUN server learns the address your device is seen at. A TURN relay sees the addresses of the people you call and how much is sent, never what is said: that stays sealed between the two devices.";

export type RelayKind = "stun" | "turn";
export type Parsed = { ok: true; url: string; kind: RelayKind } | { ok: false; why: string };

const HOST_NAME = /^(?=.{1,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*$/;
const IPV6 = /^\[[0-9a-f:.]{2,45}\]$/;

/**
 * What the person typed, as a server's address, or why it is not one. `stun:`, `turn:` and `turns:` and nothing
 * else; a host's name or number; a port from 1 to 65535 if one is said; `?transport=udp` or `tcp` for a relay only.
 */
export const parseRelayUrl = (typed: string): Parsed => {
    const text = typed.trim();
    if (!text) return { ok: false, why: "Type a server's address, such as turn:relay.example.com:3478." };
    if (text.length > MAX_RELAY_URL) return { ok: false, why: "That address is too long." };
    const colon = text.indexOf(":");
    const scheme = colon < 0 ? "" : text.slice(0, colon).toLowerCase();
    if (scheme !== "stun" && scheme !== "turn" && scheme !== "turns") return { ok: false, why: "The address must start with stun:, turn: or turns:." };
    let rest = text.slice(colon + 1);
    if (rest.startsWith("//")) return { ok: false, why: "No // after the colon: write it as turn:relay.example.com:3478." };
    let transport = "";
    const query = rest.indexOf("?");
    if (query >= 0) {
        const said = rest.slice(query + 1).toLowerCase();
        rest = rest.slice(0, query);
        if (scheme === "stun") return { ok: false, why: "A stun: address takes nothing after a question mark." };
        if (said !== "transport=udp" && said !== "transport=tcp") return { ok: false, why: "After the question mark only transport=udp or transport=tcp." };
        transport = `?${said}`;
    }
    let host = rest.toLowerCase();
    let port = "";
    const at = host.startsWith("[") ? host.indexOf("]:") + 1 : host.lastIndexOf(":");
    if (at > 0) {
        port = host.slice(at + 1);
        host = host.slice(0, at);
    }
    if (!host || !(host.startsWith("[") ? IPV6.test(host) : HOST_NAME.test(host))) return { ok: false, why: "That is not a server's name: write it as relay.example.com, with no spaces, slashes or @." };
    if (at > 0) {
        if (!/^[0-9]{1,5}$/.test(port) || Number(port) < 1 || Number(port) > 65535) return { ok: false, why: "The port is a number from 1 to 65535." };
        port = `:${Number(port)}`;
    }
    return { ok: true, url: `${scheme}:${host}${port}${transport}`, kind: scheme === "stun" ? "stun" : "turn" };
};

export type Added = { ok: true; relays: Relays } | { ok: false; why: string };

/** The list with one more server, switched on; or why it is not added. */
export const addRelay = (now: Relays, typed: { url: string; username: string; credential: string }): Added => {
    const parsed = parseRelayUrl(typed.url);
    if (!parsed.ok) return parsed;
    if (now.servers.length >= MAX_RELAYS) return { ok: false, why: `No more than ${MAX_RELAYS} servers: remove one first.` };
    if (now.servers.some((server) => server.url === parsed.url)) return { ok: false, why: "That server is in your list already." };
    const username = typed.username.trim();
    const credential = typed.credential;
    if (username.length > MAX_RELAY_SECRET || credential.length > MAX_RELAY_SECRET) return { ok: false, why: "That username or password is too long." };
    if (parsed.kind === "turn" && (!username || !credential)) return { ok: false, why: "A relay (turn:) needs the username and the password its operator gave you." };
    if (parsed.kind === "stun" && (username || credential)) return { ok: false, why: "A stun: server takes no username or password: leave them empty." };
    return { ok: true, relays: { ...now, servers: [...now.servers, { url: parsed.url, username, credential, on: true }] } };
};

const text = (value: unknown, most: number): value is string => typeof value === "string" && value.length <= most;

/** What is taken of a `relays` setting read from anywhere: every entry that is not well made is left out. Undefined: not such a setting. */
export const cleanRelays = (value: unknown): Relays | undefined => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
    const said = value as { servers?: unknown; first?: unknown; relayOnly?: unknown };
    const servers: RelayServer[] = [];
    for (const entry of Array.isArray(said.servers) ? said.servers : []) {
        const of = entry as { url?: unknown; username?: unknown; credential?: unknown; on?: unknown } | null;
        if (!of || !text(of.url, MAX_RELAY_URL) || !text(of.username, MAX_RELAY_SECRET) || !text(of.credential, MAX_RELAY_SECRET) || typeof of.on !== "boolean") continue;
        const parsed = parseRelayUrl(of.url);
        if (!parsed.ok || parsed.url !== of.url || servers.some((server) => server.url === of.url)) continue;
        if (parsed.kind === "turn" ? !of.username || !of.credential : !!of.username || !!of.credential) continue;
        servers.push({ url: of.url, username: of.username, credential: of.credential, on: of.on });
        if (servers.length >= MAX_RELAYS) break;
    }
    return { servers, first: said.first === "own" ? "own" : "host", relayOnly: said.relayOnly === true };
};

export const kindOf = (server: Pick<RelayServer, "url">): RelayKind => (server.url.startsWith("stun:") ? "stun" : "turn");

export type HostFailure = "no-host" | "no-allowance" | "host-unreachable";
/**
 * WHAT THE PERSON'S HOST SAID (its door `GET /v1/ice` of x-files, with a host session; the Hosts work's
 * XFILES.md, "The relay"; the store library's `HostStore.ice()`): ONE entry in the shape a browser takes, or null
 * where that host runs no relay (404 `no-relay`: a host like any other, the next listed host is asked).
 * `expiresMs`: when the credential ends (ms since 1970; they last an hour). `refreshMs`: how long before that to
 * ask again (ten minutes).
 */
export type HostEntry = { urls: string[]; username: string; credential: string; expiresMs: number; refreshMs: number };
/**
 * The answer of the first listed host that offers a relay, and why there is none:
 *   "no-host":          no host in the person's list offers a relay;
 *   "no-allowance":     429 `over-allowance`: this month's transfer at that host is used;
 *   "host-unreachable": it did not answer, or its challenge was not verified (that host is not used).
 * (429 `too-often` is no failure: the entry already held is kept.)
 */
export type HostIce = { entry: HostEntry | null; failure: HostFailure | null };
export const NO_HOST_ICE: HostIce = { entry: null, failure: null };

/** What an app is handed (common-lib dock.ts `IceServers`). */
export type IceAnswer = {
    stun: string[];
    turn: { urls: string | string[]; username: string; credential: string; expires: number; refreshAt: number; from: "host" | "own" }[];
    relayOnly: boolean;
    hostFailure: HostFailure | null;
};

/**
 * THE MERGE: the host's entry is ADDED to the person's own servers that are switched on, never in their place, in
 * the order the person chose. The person's own never expire (`expires: 0`, `refreshAt: 0`); the host's entry says
 * when it ends and when to ask again (seconds since 1970). A host that failed takes nothing away from the
 * person's own. (The host's entry is one set of addresses with one credential: it is handed over whole, among the
 * relays; a browser sends a STUN address no credential.)
 */
export const iceOf = (relays: Relays | undefined, host: HostIce): IceAnswer => {
    const mine = (relays ?? RELAYS_DEFAULT).servers.filter((server) => server.on);
    const ownStun = mine.filter((server) => kindOf(server) === "stun").map((server) => server.url);
    const ownTurn = mine.filter((server) => kindOf(server) === "turn").map((server) => ({ urls: server.url, username: server.username, credential: server.credential, expires: 0, refreshAt: 0, from: "own" as const }));
    const of = host.entry;
    const hostTurn = of && of.urls.length ? [{ urls: of.urls, username: of.username, credential: of.credential, expires: Math.floor(of.expiresMs / 1000), refreshAt: Math.floor((of.expiresMs - of.refreshMs) / 1000), from: "host" as const }] : [];
    const ownFirst = relays?.first === "own";
    return {
        stun: ownStun,
        turn: ownFirst ? [...ownTurn, ...hostTurn] : [...hostTurn, ...ownTurn],
        relayOnly: relays?.relayOnly === true,
        hostFailure: host.failure,
    };
};

/** What a "Test" of one server saw (relay-test.ts gathers with that server alone). */
export type TestSeen = {
    /** The kinds of the candidates gathered ("host", "srflx", "relay"), and the address of the first of the kind that was looked for. */
    kinds: string[];
    address: string | null;
    /** What the browser said went wrong with the server (`icecandidateerror`): its code and its words. */
    errors: { code: number; text: string }[];
    /** Gathering did not finish in the time given. */
    timedOut: boolean;
};
export type TestVerdict = { ok: boolean | null; words: string };

/** A test's result in plain words. `ok` null: the browser said nothing either way. */
export const testVerdict = (kind: RelayKind, seen: TestSeen): TestVerdict => {
    const refused = seen.errors.find((error) => error.code === 401 || error.code === 403 || error.code === 431 || error.code === 438 || error.code === 441);
    const quota = seen.errors.find((error) => error.code === 486 || error.code === 508);
    if (kind === "turn") {
        if (seen.kinds.includes("relay")) return { ok: true, words: "It answered and will relay for you." };
        if (refused) return { ok: false, words: "It answered, and refused the username or password." };
        if (quota) return { ok: false, words: "It answered, and has no room for you now." };
        return { ok: false, words: seen.timedOut ? "No answer in time: check the address and the port." : "No answer: check the address and the port." };
    }
    if (seen.kinds.includes("srflx")) return { ok: true, words: seen.address ? `It answered: it sees you at ${seen.address}.` : "It answered." };
    if (seen.errors.length) return { ok: false, words: "No answer: check the address and the port." };
    if (seen.timedOut) return { ok: false, words: "No answer in time: check the address and the port." };
    // (A browser gives no new address where the server sees the one the device already has, and some say nothing of a server that is silent.)
    return { ok: null, words: "Nothing new was learned: either it sees the address this device already has, or this browser does not say when a server is silent." };
};
