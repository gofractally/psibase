// THE ICE SERVERS OF A CONNECTION: the ONE place the page obtains them.
//
// The list is the dock's word (`dock.peer.iceServers()`): what the
// account's host offers (STUN and TURN with SHORT-LIVED credentials for
// the signed-in account) merged with the servers the person added in
// Settings, in the person's order. TODAY both are empty: a connection has
// host candidates only, and that is by design, not a failure. NO PUBLIC OR
// THIRD-PARTY SERVER IS EVER NAMED HERE OR ANYWHERE ELSE.
// (../../../DESIGN.md, "The ICE list", has the contract assumed.)
//
//   - `iceFor(source)` is ASKED AT THE START OF EVERY CALL (and of every
//     data-channel connection), never kept for the session;
//   - each relay's entry says WHEN TO ASK AGAIN (`refreshAt`; a host's
//     credential lasts an hour and its `refreshAt` is ten minutes before
//     the end), and `iceKeeper` asks again at the earliest of them, for as
//     long as the call lasts, and hands the new list to whoever applies
//     it (`pc.setConfiguration`);
//   - THE HOST'S FAILURE IS TYPED (`hostFailure`): "no-host" (the account
//     lists no host), "no-allowance" (its host gives this account no
//     relay), "host-unreachable" (it did not answer; a rejection of the
//     whole request is read as this). The person's own servers still
//     hold. Where there is then NO RELAY AT ALL the call goes on with the
//     devices' own addresses and the screen says so in plain words. No raw
//     error text reaches the screen;
//   - "RELAY ONLY" (the person's choice never to show an address) makes
//     the connection with `iceTransportPolicy: "relay"`; with no relay
//     server there is nothing it could connect through, and the call is
//     NOT ATTEMPTED (`blocked`);
//   - `relayOf` says WHOSE relay a connection goes through, from the
//     connection's own statistics.
import { configOf, pairOf } from "./sdp";
import type { IceServers } from "./types";

export type IceFailure = "no-host" | "no-allowance" | "host-unreachable";
const FAILURES: readonly string[] = ["no-host", "no-allowance", "host-unreachable"];

/** Who is asked: `dock.peer.iceServers`. */
export type IceSource = () => Promise<IceServers>;

export type IceList = {
    /** What a connection is made with. */
    config: RTCConfiguration;
    /** The relays (TURN) among the servers, and whose each is. */
    turn: { urls: string[]; from: "host" | "own" }[];
    /** A relay is among the servers. */
    relay: boolean;
    /** The person chose "relay only". */
    relayOnly: boolean;
    /** "Relay only" and no relay: no connection could be made, so none is attempted. */
    blocked: boolean;
    /** When the earliest credential stops holding (ms since 1970); 0: nothing here expires. */
    expires_ms: number;
    /** When the list is to be asked for again (ms since 1970: the earliest `refreshAt`); 0: never. */
    refresh_ms: number;
    /** Why the host gave nothing; null: it answered (an empty answer included). */
    failure: IceFailure | null;
};

/** The least time between two asks. */
export const REFRESH_LEAST_MS = 5_000;
/** After the host's failure it is asked again this much later, while the call lasts. */
export const RETRY_MS = 120_000;

/** THE ONE FUNCTION: the ICE list for a connection that is about to be made. Never rejects. */
export const iceFor = async (source: IceSource): Promise<IceList> => {
    let said: IceServers;
    try {
        said = await source();
    } catch {
        said = { stun: [], turn: [], hostFailure: "host-unreachable" };
    }
    const expires = said.turn.map((turn) => turn.expires).filter((at) => at > 0);
    const refresh = said.turn.map((turn) => turn.refreshAt ?? 0).filter((at) => at > 0);
    const failure = typeof said.hostFailure === "string" ? (FAILURES.includes(said.hostFailure) ? said.hostFailure : "host-unreachable") : null;
    const relayOnly = said.relayOnly === true;
    return {
        config: configOf(said),
        turn: said.turn.map((turn) => ({ urls: [turn.urls].flat(), from: turn.from ?? "host" })),
        relay: said.turn.length > 0,
        relayOnly,
        blocked: relayOnly && said.turn.length === 0,
        expires_ms: expires.length ? Math.min(...expires) * 1000 : 0,
        refresh_ms: refresh.length ? Math.min(...refresh) * 1000 : 0,
        failure,
    };
};

/** When the list is to be asked for again, from `now`; null: never (nothing expires, and nothing failed). */
export const refreshIn = (list: IceList, now: number): number | null => {
    const due = list.refresh_ms ? Math.max(REFRESH_LEAST_MS, list.refresh_ms - now) : null;
    if (list.failure) return due === null ? RETRY_MS : Math.min(due, RETRY_MS);
    return due;
};

export type IceKeeper = {
    /** The list as it is now (the first ask, until a later one answered). */
    list(): Promise<IceList>;
    stop(): void;
};

/**
 * THE LIST OF ONE CALL, KEPT FRESH: asked now (or `first`, where the call's start asked already), and again before
 * it expires, until `stop`. `changed` is told every list after the first.
 */
export const iceKeeper = (source: IceSource, changed: (list: IceList) => void, first?: IceList): IceKeeper => {
    let over = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const plan = (list: IceList, wait = refreshIn(list, Date.now())) => {
        if (over || wait === null) return;
        timer = setTimeout(() => {
            const next = iceFor(source);
            void next.then((got) => {
                if (over) return;
                // (An answer that lost the relays does not take away ones whose credentials still hold: asked again
                // when they stop holding, or in two minutes, whichever is first.)
                const left = list.expires_ms ? list.expires_ms - Date.now() : Infinity;
                if (list.relay && !got.relay && got.failure !== null && left > 0) return plan(list, Math.max(REFRESH_LEAST_MS, Math.min(RETRY_MS, left)));
                now = next;
                changed(got);
                plan(got);
            });
        }, wait);
    };
    let now = first ? Promise.resolve(first) : iceFor(source);
    void now.then(plan);
    return {
        list: () => now,
        stop() {
            over = true;
            clearTimeout(timer);
        },
    };
};

/**
 * WHOSE RELAY a connection goes through, from its statistics and the list it was made with: null where this
 * device's side of the pair in use is not a relay, or where it cannot be told. The candidate's `url` is matched to
 * the server it came from; where the browser gives no url and only one source has relays, it is that one.
 */
export const relayOf = (stats: Record<string, unknown>[], turn: IceList["turn"]): "host" | "own" | null => {
    const local = pairOf(stats)?.local;
    if (!local || local.candidateType !== "relay") return null;
    const hostOf = (url: string) => url.replace(/^turns?:/i, "").replace(/\?.*$/, "").toLowerCase();
    const url = typeof local.url === "string" ? hostOf(local.url) : "";
    const found = url ? turn.find((one) => one.urls.some((u) => hostOf(u) === url)) : undefined;
    if (found) return found.from;
    const sources = new Set(turn.map((one) => one.from));
    return sources.size === 1 ? [...sources][0] : null;
};

/** What the call's screen says: plain words, never an error's. */
export const NO_RELAY = "No relay available: this call works only where the two devices can reach each other directly, such as on the same network.";
export const ALLOWANCE_USED = "This month's transfer at your host is used: the call goes on without its relay.";
export const RELAY_ONLY_NO_RELAY = "Relay only is on in Settings and there is no relay server: this call cannot connect.";
/** The path in use, in words. */
export const pathSaid = (route: "direct" | "relayed", from: "host" | "own" | null): string => (route === "direct" ? "Direct" : from === "host" ? "Via your host's relay" : from === "own" ? "Via your own relay server" : "Via a relay");
