// The person's own STUN and TURN servers: what is taken as an address, what is kept, and the merge an app is handed.
// (No server is named here but example.com and numbers of this machine, and nothing is contacted.)
import { describe, expect, it } from "vitest";
import { type Relays, MAX_RELAYS, NO_HOST_ICE, RELAYS_DEFAULT, addRelay, cleanRelays, iceOf, parseRelayUrl, testVerdict } from "./relays";

const url = (typed: string) => {
    const parsed = parseRelayUrl(typed);
    return parsed.ok ? parsed.url : null;
};

describe("a server's address", () => {
    it("takes stun:, turn: and turns: and writes them one way", () => {
        expect(url("stun:stun.example.com")).toBe("stun:stun.example.com");
        expect(url("  STUN:Stun.Example.com:3478 ")).toBe("stun:stun.example.com:3478");
        expect(url("turn:relay.example.com:03478?transport=TCP")).toBe("turn:relay.example.com:3478?transport=tcp");
        expect(url("turns:relay.example.com:5349")).toBe("turns:relay.example.com:5349");
        expect(url("turn:127.0.0.1:3478")).toBe("turn:127.0.0.1:3478");
        expect(url("turn:[::1]:3478")).toBe("turn:[::1]:3478");
        expect(url("stun:[2001:db8::1]")).toBe("stun:[2001:db8::1]");
    });
    it("takes no other scheme", () => {
        for (const typed of ["", "relay.example.com", "https://relay.example.com", "http:relay.example.com", "stuns:relay.example.com", "javascript:alert(1)", "ws:relay.example.com"]) expect(url(typed)).toBeNull();
    });
    it("takes no port that is not one", () => {
        for (const typed of ["turn:relay.example.com:0", "turn:relay.example.com:65536", "turn:relay.example.com:abc", "turn:relay.example.com:", "turn:relay.example.com:123456"]) expect(url(typed)).toBeNull();
        expect(url("turn:relay.example.com:65535")).toBe("turn:relay.example.com:65535");
    });
    it("takes no host that is not one, and nothing after it but a relay's transport", () => {
        for (const typed of ["turn:", "turn://relay.example.com", "turn:user@relay.example.com", "turn:relay example.com", "turn:relay.example.com/path", "turn:-relay.example.com", "stun:stun.example.com?transport=udp", "turn:relay.example.com?transport=sctp", "turn:relay.example.com?x=1", `turn:${"a".repeat(300)}.example.com`]) expect(url(typed)).toBeNull();
    });
    it("says why in plain words", () => {
        const parsed = parseRelayUrl("https://relay.example.com");
        expect(parsed.ok).toBe(false);
        expect(!parsed.ok && parsed.why).toBe("The address must start with stun:, turn: or turns:.");
    });
});

describe("the person's list", () => {
    it("is empty and off until the person adds something", () => {
        expect(RELAYS_DEFAULT).toEqual({ servers: [], first: "host", relayOnly: false });
        expect(iceOf(undefined, NO_HOST_ICE)).toEqual({ stun: [], turn: [], relayOnly: false, hostFailure: null });
        expect(iceOf(RELAYS_DEFAULT, NO_HOST_ICE)).toEqual({ stun: [], turn: [], relayOnly: false, hostFailure: null });
    });
    it("adds a server switched on, a relay only with its username and password", () => {
        const stun = addRelay(RELAYS_DEFAULT, { url: "stun:stun.example.com:3478", username: "", credential: "" });
        expect(stun.ok && stun.relays.servers).toEqual([{ url: "stun:stun.example.com:3478", username: "", credential: "", on: true }]);
        expect(addRelay(RELAYS_DEFAULT, { url: "turn:relay.example.com", username: "", credential: "" }).ok).toBe(false);
        expect(addRelay(RELAYS_DEFAULT, { url: "turn:relay.example.com", username: "me", credential: "" }).ok).toBe(false);
        expect(addRelay(RELAYS_DEFAULT, { url: "stun:stun.example.com", username: "me", credential: "x" }).ok).toBe(false);
        const turn = addRelay(RELAYS_DEFAULT, { url: "turn:relay.example.com", username: " me ", credential: " p w " });
        expect(turn.ok && turn.relays.servers[0]).toEqual({ url: "turn:relay.example.com", username: "me", credential: " p w ", on: true });
    });
    it("takes no server twice and no more than the cap", () => {
        let now: Relays = RELAYS_DEFAULT;
        for (let i = 0; i < MAX_RELAYS; ++i) {
            const added = addRelay(now, { url: `stun:s${i}.example.com`, username: "", credential: "" });
            expect(added.ok).toBe(true);
            if (added.ok) now = added.relays;
        }
        expect(addRelay(now, { url: "stun:more.example.com", username: "", credential: "" }).ok).toBe(false);
        expect(addRelay({ ...now, servers: now.servers.slice(0, 1) }, { url: "STUN:s0.example.com", username: "", credential: "" }).ok).toBe(false);
    });
    it("keeps of a stored setting only what is well made", () => {
        expect(cleanRelays(undefined)).toBeUndefined();
        expect(cleanRelays([])).toBeUndefined();
        expect(cleanRelays({})).toEqual(RELAYS_DEFAULT);
        const cleaned = cleanRelays({
            servers: [
                { url: "stun:stun.example.com", username: "", credential: "", on: true },
                { url: "stun:stun.example.com", username: "", credential: "", on: false },
                { url: "https://x.example.com", username: "", credential: "", on: true },
                { url: "TURN:relay.example.com", username: "a", credential: "b", on: true },
                { url: "turn:relay.example.com", username: "", credential: "", on: true },
                { url: "turn:relay.example.com", username: "a", credential: "b", on: "yes" },
                { url: "turn:relay.example.com:3478", username: "a", credential: "b", on: false },
                null,
                "turn:relay.example.com",
            ],
            first: "own",
            relayOnly: true,
            more: 1,
        });
        expect(cleaned).toEqual({
            servers: [
                { url: "stun:stun.example.com", username: "", credential: "", on: true },
                { url: "turn:relay.example.com:3478", username: "a", credential: "b", on: false },
            ],
            first: "own",
            relayOnly: true,
        });
        expect(cleanRelays({ servers: Array.from({ length: 20 }, (_, i) => ({ url: `stun:s${i}.example.com`, username: "", credential: "", on: true })) })?.servers.length).toBe(MAX_RELAYS);
        expect(cleanRelays({ first: "neither", relayOnly: "yes" })).toEqual(RELAYS_DEFAULT);
    });
});

describe("what an app is handed", () => {
    const mine: Relays = {
        servers: [
            { url: "stun:stun.example.com", username: "", credential: "", on: true },
            { url: "turn:relay.example.com", username: "me", credential: "secret", on: true },
            { url: "turn:off.example.com", username: "me", credential: "secret", on: false },
            { url: "stun:off.example.com", username: "", credential: "", on: false },
        ],
        first: "host",
        relayOnly: false,
    };
    // (As the host's door answers: one entry, an hour's credential, asked again ten minutes before its end.)
    const host = { entry: { urls: ["stun:host.example.com:3478", "turn:host.example.com:3478"], username: "1900000000:alice.chat", credential: "c", expiresMs: 1_900_000_000_000, refreshMs: 600_000 }, failure: null };

    it("only the servers that are switched on", () => {
        const said = iceOf(mine, NO_HOST_ICE);
        expect(said.stun).toEqual(["stun:stun.example.com"]);
        expect(said.turn).toEqual([{ urls: "turn:relay.example.com", username: "me", credential: "secret", expires: 0, refreshAt: 0, from: "own" }]);
    });
    it("the host's entry is added to the person's own, first or after them as the person chose", () => {
        const hostFirst = iceOf(mine, host);
        expect(hostFirst.stun).toEqual(["stun:stun.example.com"]);
        expect(hostFirst.turn.map((turn) => turn.from)).toEqual(["host", "own"]);
        expect(hostFirst.turn[0]).toEqual({ urls: ["stun:host.example.com:3478", "turn:host.example.com:3478"], username: "1900000000:alice.chat", credential: "c", expires: 1_900_000_000, refreshAt: 1_899_999_400, from: "host" });
        const ownFirst = iceOf({ ...mine, first: "own" }, host);
        expect(ownFirst.turn.map((turn) => turn.from)).toEqual(["own", "host"]);
        // (With no server of the person's own: the host's alone.)
        expect(iceOf(undefined, host).turn.map((turn) => turn.from)).toEqual(["host"]);
    });
    it("a host that runs no relay adds nothing, and that is no failure", () => {
        expect(iceOf(mine, { entry: null, failure: null }).turn.map((turn) => turn.from)).toEqual(["own"]);
        expect(iceOf(mine, { entry: { ...host.entry, urls: [] }, failure: null }).turn.length).toBe(1);
    });
    it("the person's own still hold where the host failed, and the failure is said", () => {
        const said = iceOf(mine, { entry: null, failure: "host-unreachable" });
        expect(said.hostFailure).toBe("host-unreachable");
        expect(said.turn.length).toBe(1);
    });
    it("relay only is the person's word, with or without a relay", () => {
        expect(iceOf({ ...mine, relayOnly: true }, host).relayOnly).toBe(true);
        expect(iceOf({ ...RELAYS_DEFAULT, relayOnly: true }, NO_HOST_ICE)).toEqual({ stun: [], turn: [], relayOnly: true, hostFailure: null });
    });
});

describe("a test's result", () => {
    const none = { kinds: ["host"], address: null, errors: [], timedOut: false };
    it("a relay that gave an address answered", () => {
        expect(testVerdict("turn", { ...none, kinds: ["host", "relay"] })).toEqual({ ok: true, words: "It answered and will relay for you." });
    });
    it("a relay that refused the password says so", () => {
        expect(testVerdict("turn", { ...none, errors: [{ code: 401, text: "Unauthorized" }] })).toEqual({ ok: false, words: "It answered, and refused the username or password." });
        expect(testVerdict("turn", { ...none, errors: [{ code: 486, text: "Allocation Quota Reached" }] }).words).toBe("It answered, and has no room for you now.");
    });
    it("a relay that is silent", () => {
        expect(testVerdict("turn", { ...none, errors: [{ code: 701, text: "STUN host lookup received error." }] }).ok).toBe(false);
        expect(testVerdict("turn", { ...none, timedOut: true }).words).toBe("No answer in time: check the address and the port.");
        expect(testVerdict("turn", { ...none, kinds: ["host", "srflx"] }).ok).toBe(false);
    });
    it("a STUN server that answered says the address it sees", () => {
        expect(testVerdict("stun", { ...none, kinds: ["host", "srflx"], address: "203.0.113.7" })).toEqual({ ok: true, words: "It answered: it sees you at 203.0.113.7." });
    });
    it("a STUN server that is silent, and one of which the browser says nothing", () => {
        expect(testVerdict("stun", { ...none, errors: [{ code: 701, text: "" }] }).ok).toBe(false);
        expect(testVerdict("stun", { ...none, timedOut: true }).ok).toBe(false);
        expect(testVerdict("stun", none).ok).toBeNull();
    });
    it("never shows the browser's own words", () => {
        expect(testVerdict("turn", { ...none, errors: [{ code: 701, text: "<raw>" }] }).words).not.toContain("raw");
    });
});
