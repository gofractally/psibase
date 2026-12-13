// The one function the ICE list comes from (./ice.ts): today's answer, the
// three typed failures, and when the list is asked for again.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ALLOWANCE_USED, type IceList, NO_RELAY, REFRESH_LEAST_MS, RELAY_ONLY_NO_RELAY, RETRY_MS, iceFor, iceKeeper, pathSaid, refreshIn, relayOf } from "./ice";
import type { IceServers } from "./types";

const T0 = 1_800_000_000_000;
/** A relay whose credential holds until `expiresMs` and is to be asked for again a minute before (0: never). */
const BEFORE = 60_000;
const turn = (expiresMs: number, name = "u") => ({ urls: "turn:relay.host.example:3478", username: name, credential: "c", expires: expiresMs / 1000, refreshAt: expiresMs ? (expiresMs - BEFORE) / 1000 : 0 });
const settle = async () => {
    for (let i = 0; i < 6; i++) await Promise.resolve();
};

beforeEach(() => void vi.useFakeTimers({ now: T0 }));
afterEach(() => void vi.useRealTimers());

const NONE = { config: { iceServers: [] }, turn: [], relay: false, relayOnly: false, blocked: false, expires_ms: 0, refresh_ms: 0, failure: null };

describe("the ICE list of a connection", () => {
    it("today is the dock's two empty lists: no server, no relay, nothing that expires, and NO failure", async () => {
        expect(await iceFor(async () => ({ stun: [], turn: [] }))).toEqual(NONE);
        expect(await iceFor(async () => ({ stun: [], turn: [], relayOnly: false, hostFailure: null }))).toEqual(NONE);
    });

    it("takes the host's and the person's own servers in the order given, with the earliest expiry of the credentials that expire", async () => {
        const list = await iceFor(async () => ({
            stun: ["stun:relay.host.example:3478"],
            turn: [{ ...turn(T0 + 600_000), from: "host" as const }, { ...turn(T0 + 300_000, "v"), from: "host" as const }, { urls: ["turn:127.0.0.1:3478", "turns:127.0.0.1:5349"], username: "", credential: "", expires: 0, from: "own" as const }],
        }));
        expect(list.config).toEqual({
            iceServers: [
                { urls: "stun:relay.host.example:3478" },
                { urls: "turn:relay.host.example:3478", username: "u", credential: "c" },
                { urls: "turn:relay.host.example:3478", username: "v", credential: "c" },
                { urls: ["turn:127.0.0.1:3478", "turns:127.0.0.1:5349"] },
            ],
        });
        expect(list.turn).toEqual([
            { urls: ["turn:relay.host.example:3478"], from: "host" },
            { urls: ["turn:relay.host.example:3478"], from: "host" },
            { urls: ["turn:127.0.0.1:3478", "turns:127.0.0.1:5349"], from: "own" },
        ]);
        expect([list.relay, list.expires_ms, list.refresh_ms, list.failure, list.blocked]).toEqual([true, T0 + 300_000, T0 + 240_000, null, false]);
    });

    it.each(["no-host", "no-allowance", "host-unreachable"] as const)("types the host's failure %s: host candidates only, and never rejects", async (code) => {
        expect(await iceFor(async () => ({ stun: [], turn: [], hostFailure: code }))).toEqual({ ...NONE, failure: code });
    });

    it("keeps the person's own servers when the host fails", async () => {
        const list = await iceFor(async () => ({ stun: [], turn: [{ urls: "turn:127.0.0.1:3478", username: "me", credential: "pw", expires: 0, from: "own" as const }], hostFailure: "host-unreachable" as const }));
        expect([list.relay, list.failure, list.expires_ms, list.refresh_ms]).toEqual([true, "host-unreachable", 0, 0]);
        expect(list.config.iceServers).toEqual([{ urls: "turn:127.0.0.1:3478", username: "me", credential: "pw" }]);
    });

    it("reads a rejection, and a failure it cannot name, as host-unreachable; the screen's words carry none of the error's", async () => {
        expect(await iceFor(() => Promise.reject(new Error("TypeError: fetch failed at 10.0.0.7")))).toEqual({ ...NONE, failure: "host-unreachable" });
        expect((await iceFor(async () => ({ stun: [], turn: [], hostFailure: "teapot" as never }))).failure).toBe("host-unreachable");
        expect(NO_RELAY + RELAY_ONLY_NO_RELAY + ALLOWANCE_USED).not.toMatch(/Error|fetch|raw/);
    });

    it("relay only makes the connection with the relay policy, and with no relay server is blocked: nothing is attempted", async () => {
        const withOne = await iceFor(async () => ({ stun: [], turn: [{ ...turn(0), from: "own" as const }], relayOnly: true }));
        expect(withOne.config.iceTransportPolicy).toBe("relay");
        expect([withOne.relayOnly, withOne.blocked]).toEqual([true, false]);
        const withNone = await iceFor(async () => ({ stun: ["stun:relay.host.example"], turn: [], relayOnly: true }));
        expect([withNone.relayOnly, withNone.blocked]).toEqual([true, true]);
        expect((await iceFor(async () => ({ stun: [], turn: [] }))).config.iceTransportPolicy).toBeUndefined();
    });

    it("is asked again at the earliest `refreshAt` (a host's: ten minutes before its hour ends), never sooner than five seconds, and two minutes after the host's failure", () => {
        const list = (more: Partial<IceList>): IceList => ({ ...NONE, relay: true, ...more });
        expect(refreshIn(list({ relay: false }), T0)).toBeNull();
        // (A credential that expires but names no time to ask again is not asked for again.)
        expect(refreshIn(list({ expires_ms: T0 + 600_000 }), T0)).toBeNull();
        expect(refreshIn(list({ expires_ms: T0 + 3_600_000, refresh_ms: T0 + 3_000_000 }), T0)).toBe(3_000_000);
        expect(refreshIn(list({ refresh_ms: T0 + 1000 }), T0)).toBe(REFRESH_LEAST_MS);
        expect(refreshIn(list({ refresh_ms: T0 - 1000 }), T0)).toBe(REFRESH_LEAST_MS);
        expect(refreshIn(list({ relay: false, failure: "no-host" }), T0)).toBe(RETRY_MS);
        expect(refreshIn(list({ failure: "no-host", refresh_ms: T0 + 40_000 }), T0)).toBe(40_000);
    });

    it("takes a host's one entry (its STUN and TURN addresses together) whole", async () => {
        const urls = ["stun:relay.host.example:3478", "turn:relay.host.example:3478?transport=udp", "turns:relay.host.example:5349"];
        const list = await iceFor(async () => ({ stun: [], turn: [{ urls, username: "1800003600:alice", credential: "c", expires: T0 / 1000 + 3600, refreshAt: T0 / 1000 + 3000, from: "host" as const }] }));
        expect(list.config.iceServers).toEqual([{ urls, username: "1800003600:alice", credential: "c" }]);
        expect([list.expires_ms, list.refresh_ms]).toEqual([T0 + 3_600_000, T0 + 3_000_000]);
    });
});

describe("the path in use", () => {
    const stats = (local: Record<string, unknown>, remote = "host") => [
        { type: "transport", id: "t", selectedCandidatePairId: "p" },
        { type: "candidate-pair", id: "p", localCandidateId: "a", remoteCandidateId: "b" },
        { type: "local-candidate", id: "a", ...local },
        { type: "remote-candidate", id: "b", candidateType: remote },
    ];
    const host = { urls: ["turn:relay.host.example:3478?transport=udp"], from: "host" as const };
    const own = { urls: ["turn:127.0.0.1:3478", "turns:127.0.0.1:5349"], from: "own" as const };

    it("is whose relay this device's candidate came from, by the candidate's url", () => {
        expect(relayOf(stats({ candidateType: "relay", url: "turn:relay.host.example:3478?transport=tcp" }), [host, own])).toBe("host");
        expect(relayOf(stats({ candidateType: "relay", url: "turns:127.0.0.1:5349" }), [host, own])).toBe("own");
    });

    it("where the browser gives no url: the one source that has relays, and nobody's where both have", () => {
        expect(relayOf(stats({ candidateType: "relay" }), [own])).toBe("own");
        expect(relayOf(stats({ candidateType: "relay" }), [host, host])).toBe("host");
        expect(relayOf(stats({ candidateType: "relay" }), [host, own])).toBeNull();
        expect(relayOf(stats({ candidateType: "relay", url: "turn:other.example:1" }), [host, own])).toBeNull();
    });

    it("is nobody's where this device's side is not a relay, or nothing is selected", () => {
        expect(relayOf(stats({ candidateType: "host" }), [host])).toBeNull();
        expect(relayOf(stats({ candidateType: "srflx" }, "relay"), [host])).toBeNull();
        expect(relayOf([], [host])).toBeNull();
    });

    it("is said in plain words", () => {
        expect([pathSaid("direct", null), pathSaid("relayed", "host"), pathSaid("relayed", "own"), pathSaid("relayed", null)]).toEqual(["Direct", "Via your host's relay", "Via your own relay server", "Via a relay"]);
    });
});

describe("the ICE list of a call, kept fresh", () => {
    it("asks at the start, again before each expiry for as long as the call lasts, and stops with it", async () => {
        let asked = 0;
        const source = async (): Promise<IceServers> => ({ stun: [], turn: [turn(Date.now() + 600_000, `u${++asked}`)] });
        const changed: IceList[] = [];
        const keeper = iceKeeper(source, (list) => changed.push(list));
        expect(asked).toBe(1);
        expect((await keeper.list()).expires_ms).toBe(T0 + 600_000);
        await vi.advanceTimersByTimeAsync(600_000 - BEFORE - 1);
        expect(asked).toBe(1);
        await vi.advanceTimersByTimeAsync(1);
        await settle();
        expect(asked).toBe(2);
        expect(changed).toHaveLength(1);
        expect(changed[0].expires_ms).toBe(T0 + 540_000 + 600_000);
        expect(await keeper.list()).toBe(changed[0]);
        await vi.advanceTimersByTimeAsync(540_000);
        await settle();
        expect(asked).toBe(3);
        keeper.stop();
        await vi.advanceTimersByTimeAsync(3_600_000);
        expect(asked).toBe(3);
    });

    it("never asks again where nothing expires (today)", async () => {
        let asked = 0;
        const keeper = iceKeeper(async () => (asked++, { stun: [], turn: [] }), () => undefined);
        await vi.advanceTimersByTimeAsync(24 * 3_600_000);
        expect(asked).toBe(1);
        keeper.stop();
    });

    it("asks again two minutes after a failure; a failed refresh does not take away a relay that still holds", async () => {
        const failed = async (hostFailure: "host-unreachable" | "no-allowance"): Promise<IceServers> => ({ stun: [], turn: [], hostFailure });
        const answers: (() => Promise<IceServers>)[] = [() => failed("host-unreachable"), async () => ({ stun: [], turn: [turn(T0 + RETRY_MS + 200_000)] }), () => failed("no-allowance"), () => failed("no-allowance")];
        let asked = 0;
        const changed: IceList[] = [];
        const keeper = iceKeeper(() => answers[asked++](), (list) => changed.push(list));
        expect((await keeper.list()).failure).toBe("host-unreachable");
        await vi.advanceTimersByTimeAsync(RETRY_MS);
        await settle();
        expect(changed.map((l) => [l.relay, l.failure])).toEqual([[true, null]]);
        // The refresh (a minute before the expiry) fails while the credential still holds: the relay stays.
        await vi.advanceTimersByTimeAsync(200_000 - BEFORE);
        await settle();
        expect(asked).toBe(3);
        expect(changed).toHaveLength(1);
        expect((await keeper.list()).relay).toBe(true);
        // Asked again later, after it expired: now the call is told it has none.
        await vi.advanceTimersByTimeAsync(RETRY_MS);
        await settle();
        expect(changed.map((l) => l.failure)).toEqual([null, "no-allowance"]);
        keeper.stop();
    });
});
