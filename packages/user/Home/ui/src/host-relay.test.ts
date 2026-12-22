// The relay of the person's own host as the dock hands it out (./host-relay.ts), without a browser and without a node:
// THE HOST IS PLAYED (what the node-local service `x-files` does at its door `GET /v1/ice`, in a few lines, answered
// as the envelope of `POST /v1/as` hands an answer over, its record packed by psio as the service packs it), the
// person's list of hosts is the test's, and the clock is the test's.
import { createHmac } from "node:crypto";

import { describe, expect, it } from "vitest";

import { type HostSaid, type Servers, hostRelayOf, joined, refusalOf, serversOf } from "./host-relay";
import { Ice, iceOf } from "./host-relay-codec";

const settle = async () => {
    for (let i = 0; i < 40; ++i) await Promise.resolve();
};

/** A clock and its timers, the test's own. */
const clock = () => {
    let now = 1_797_000_000_000;
    let timers: { at: number; run(): void }[] = [];
    return {
        now: () => now,
        later: (run: () => void, ms: number) => {
            const timer = { at: now + ms, run };
            timers.push(timer);
            return () => void (timers = timers.filter((t) => t !== timer));
        },
        pass: (ms: number) => {
            now += ms;
            const due = timers.filter((t) => t.at <= now);
            timers = timers.filter((t) => t.at > now);
            for (const t of due) t.run();
        },
        waiting: () => timers.length,
    };
};

// THE FIGURES, WRITTEN OUT HERE AND NOT TAKEN FROM THE FILE UNDER TEST (a figure changed there is seen here).
const MINUTE = 60_000;
/** The wire's own (packages/local/XFiles/wire/src/lib.rs): a credential lasts an hour (`ICE_MS`) and is asked for again ten minutes before its end (`ICE_REFRESH_MS`); thirty an hour (`ICE_PER_HOUR`). */
const ICE_MS = 60 * MINUTE;
const REFRESH_MS = 10 * MINUTE;
const PER_HOUR = 30;
/** The host's own bounds on what it names (the service's `/config`): eight addresses of 200 letters. */
const MAX_URLS = 8;
const MAX_URL = 200;
/** The dock's: a name or a password of at most 128 letters, an answer of at most 4096 bytes. */
const MAX_TEXT = 128;
const MAX_ANSWER = 4096;
/** The dock's: an app waits four seconds for the host, and an answer without servers stands for thirty. */
const WAIT_MS = 4000;
const HOLD_MS = 30_000;
const SECRET = "the secret the host shares with its relay";
const RELAY = ["stun:turn.host.example:3478", "turn:turn.host.example:3478?transport=udp", "turns:turn.host.example:5349?transport=tcp"];
const words = (text: string) => new TextEncoder().encode(text);
/** The relay scheme's password for a name: base64 of HMAC-SHA1 under the shared secret (`wire::ice_credential`). */
const credentialOf = (username: string) => createHmac("sha1", SECRET).update(username).digest("base64");

/**
 * A HOST THAT IS PLAYED: the door `GET /v1/ice` as `serve_ice` answers it (packages/local/XFiles/service/src/lib.rs),
 * in its order: no session 401; no relay 404 `no-relay`; the vault locked 503 `locked`; no secret 503
 * `no-relay-secret`; nothing left 429 `over-allowance`; more than thirty in the hour 429 `too-often`; else the
 * record, good for an hour by the host's clock. `asked`: who it was asked for, each time it was asked.
 */
const playedHost = (time: ReturnType<typeof clock>) => {
    const state = {
        relay: RELAY,
        session: true,
        locked: false,
        secret: true,
        over: false,
        /** It gives no answer at all. */
        down: false,
        /** Its clock, against the device's. */
        ahead: 0,
        refresh: REFRESH_MS,
        /** Answers are held back until the test lets them go. */
        gate: undefined as Promise<void> | undefined,
        /** What it answers in place of its own answer. */
        instead: undefined as HostSaid | undefined,
    };
    const asked: { host: string; account: string }[] = [];
    let since = time.now();
    let given = 0;
    const refuse = (status: number, word: string, text: string): HostSaid => ({ status, state: word, body: words(text) });
    const door = (account: string): HostSaid => {
        const now = time.now() + state.ahead;
        if (state.instead) return state.instead;
        if (!state.session) return refuse(401, "", "open a session first: POST /v1/challenge, then POST /v1/session");
        if (state.relay.length === 0) return refuse(404, "no-relay", "this host runs no relay");
        if (state.locked) return refuse(503, "locked", "this host cannot sign now: its node's vault is locked, or the node has none yet");
        if (!state.secret) return refuse(503, "no-relay-secret", "this host has no relay set up: no administrator has typed the relay's secret into the node's vault");
        if (state.over) return refuse(429, "over-allowance", "what this account used here this month is more than it has paid for and than this host lets an account run up");
        if (now - since >= ICE_MS) [since, given] = [now, 0];
        if (given >= PER_HOUR) return refuse(429, "too-often", "asked for relay credentials too often: the last ones are still good");
        given++;
        const expires_ms = now + ICE_MS;
        const username = `${Math.floor(expires_ms / 1000)}:${account}.home`;
        return { status: 200, state: "", body: Ice.encodeChecked({ urls: state.relay, username, credential: credentialOf(username), expires_ms: BigInt(Math.floor(expires_ms / 1000) * 1000), refresh_ms: BigInt(state.refresh) }) };
    };
    return {
        state,
        asked,
        ask: async (host: string, account: string): Promise<HostSaid> => {
            asked.push({ host, account });
            if (state.down) throw new Error("no answer");
            const said = door(account);
            await state.gate;
            return said;
        },
    };
};

/** One account's dock, as far as the relay goes: the person's list of hosts, the played host behind it, the person's own servers. */
const dockOf = (account = "alice") => {
    const time = clock();
    const host = playedHost(time);
    const person = { account, hosts: ["myhost"] as string[] | "unread", own: { stun: [], turn: [] } as Servers, read: 0, codec: true };
    const relay = hostRelayOf({
        hosts: async () => {
            if (person.hosts === "unread") throw new Error("the registry gave no answer");
            return person.hosts;
        },
        ask: (to) => host.ask(to, person.account),
        read: async (body) => {
            person.read++;
            if (!person.codec) throw new Error("psio could not be loaded");
            return iceOf(body);
        },
        own: () => person.own,
        now: time.now,
        later: time.later,
    });
    const servers = () => relay.servers(person.account);
    return { time, host, person, relay, servers };
};

/** What the played host's credential is for an account, asked at `at` (the host's clock). */
const givenAt = (at: number, account = "alice") => {
    const expires = Math.floor((at + ICE_MS) / 1000);
    const username = `${expires}:${account}.home`;
    return { stun: [RELAY[0]], turn: [{ urls: [RELAY[1], RELAY[2]], username, credential: credentialOf(username), expires }] };
};

describe("the servers an app is handed", () => {
    it("are what the person's own host gave: its stun addresses, and its turn addresses under the one credential, which ends when the host says", async () => {
        const t = dockOf();
        t.person.hosts = ["myhost", "second"];
        const t0 = t.time.now();
        expect(await t.servers()).toEqual(givenAt(t0));
        // (Its FIRST host, for the account that is signed in, once.)
        expect(t.host.asked).toEqual([{ host: "myhost", account: "alice" }]);
    });

    it("a host that names stun addresses only gives no credential", async () => {
        const t = dockOf();
        t.host.state.relay = ["stun:turn.host.example:3478", "stun:other.host.example:3478"];
        expect(await t.servers()).toEqual({ stun: ["stun:turn.host.example:3478", "stun:other.host.example:3478"], turn: [] });
    });
});

describe("when the host is asked", () => {
    it("only when an app asks, and not again while the credential holds: the ask after the host's time to ask again makes one request", async () => {
        const t = dockOf();
        const t0 = t.time.now();
        const first = await t.servers();
        for (const later of [1000, 10 * MINUTE, ICE_MS - REFRESH_MS - 10 * MINUTE - 1000 - 1]) {
            t.time.pass(later);
            // (Whichever app's page asks: the credential is the account's.)
            expect(await t.servers()).toEqual(first);
        }
        expect(t.time.now()).toBe(t0 + ICE_MS - REFRESH_MS - 1);
        expect(t.host.asked.length).toBe(1);
        // Ten minutes before its end: the next ask gets a new one from the host.
        t.time.pass(1);
        const second = await t.servers();
        expect(t.host.asked.length).toBe(2);
        expect(second).toEqual(givenAt(t0 + ICE_MS - REFRESH_MS));
        expect(second.turn[0].username).not.toBe(first.turn[0].username);
        // And that one is kept in its turn.
        t.time.pass(MINUTE);
        expect(await t.servers()).toEqual(second);
        expect(t.host.asked.length).toBe(2);
    });

    it("never by a clock: with no app asking, a day passes and the host is not asked again, and no timer is left", async () => {
        const t = dockOf();
        await t.servers();
        expect(t.time.waiting()).toBe(0);
        for (let hour = 0; hour < 24; ++hour) {
            t.time.pass(ICE_MS);
            await settle();
        }
        expect(t.host.asked.length).toBe(1);
        expect(t.time.waiting()).toBe(0);
    });

    it("questions that come while the host is being asked wait for the one answer", async () => {
        const t = dockOf();
        let open: () => void = () => undefined;
        t.host.state.gate = new Promise<void>((go) => (open = go));
        const asked = [t.servers(), t.servers(), t.servers()];
        await settle();
        expect(t.host.asked.length).toBe(1);
        open();
        const got = await Promise.all(asked);
        expect(got).toEqual([givenAt(t.time.now()), givenAt(t.time.now()), givenAt(t.time.now())]);
        expect(t.host.asked.length).toBe(1);
    });

    it("an app waits for the host only so long: it is told `unreachable` and goes on, and the answer that comes after is kept for the next ask", async () => {
        const t = dockOf();
        let open: () => void = () => undefined;
        t.host.state.gate = new Promise<void>((go) => (open = go));
        const t0 = t.time.now();
        let got: unknown;
        void t.servers().then((servers) => (got = servers));
        await settle();
        expect(t.host.asked.length).toBe(1);
        t.time.pass(WAIT_MS - 1);
        await settle();
        expect(got).toBeUndefined();
        t.time.pass(1);
        await settle();
        expect(got).toEqual({ stun: [], turn: [], why: "unreachable" });
        // (Asked meanwhile: still the one question.)
        let next: unknown;
        void t.servers().then((servers) => (next = servers));
        await settle();
        expect(t.host.asked.length).toBe(1);
        open();
        await settle();
        expect(next).toEqual(givenAt(t0));
        expect(await t.servers()).toEqual(givenAt(t0));
        expect(t.host.asked.length).toBe(1);
        expect(t.time.waiting()).toBe(0);
    });

    it("a host whose clock is ahead cannot have its credential handed out for longer than an hour less its time to ask again", async () => {
        const t = dockOf();
        t.host.state.ahead = 2 * ICE_MS;
        await t.servers();
        t.time.pass(ICE_MS - REFRESH_MS - 1);
        await t.servers();
        expect(t.host.asked.length).toBe(1);
        t.time.pass(1);
        await t.servers();
        expect(t.host.asked.length).toBe(2);
    });

    it("a credential that is due to be asked for again as it arrives is handed to who asked and kept for nobody", async () => {
        const t = dockOf();
        t.host.state.refresh = ICE_MS;
        const t0 = t.time.now();
        expect(await t.servers()).toEqual(givenAt(t0));
        expect(await t.servers()).toEqual(givenAt(t0));
        expect(t.host.asked.length).toBe(2);
    });
});

describe("who gets none, and why", () => {
    it("an account that lists no host: empty lists and `no-host`, and no host is asked", async () => {
        const t = dockOf();
        t.person.hosts = [];
        expect(await t.servers()).toEqual({ stun: [], turn: [], why: "no-host" });
        expect(t.host.asked).toEqual([]);
    });

    it("a host that runs no relay (its 404 `no-relay`): empty lists and `no-relay`", async () => {
        const t = dockOf();
        t.host.state.relay = [];
        expect(await t.servers()).toEqual({ stun: [], turn: [], why: "no-relay" });
        expect(t.host.asked.length).toBe(1);
    });

    it("every other refusal gives empty lists and its own reason, never `no-relay` and never `no-host`", async () => {
        const cases: [string, (t: ReturnType<typeof dockOf>) => void][] = [
            ["no-relay-secret", (t) => (t.host.state.secret = false)],
            ["locked", (t) => (t.host.state.locked = true)],
            ["over-allowance", (t) => (t.host.state.over = true)],
            // (The host does not take the dock's session.)
            ["refused", (t) => (t.host.state.session = false)],
            // (A 404 that is not the host's own word for "no relay": something else answered, or the door is not there.)
            ["refused", (t) => (t.host.state.instead = { status: 404, state: "", body: words("not a door of this version") })],
            // (The word alone does not say it either: it is the door's 404 that does.)
            ["refused", (t) => (t.host.state.instead = { status: 503, state: "no-relay", body: words("") })],
            ["refused", (t) => (t.host.state.instead = { status: 500, state: "", body: words("") })],
            ["unreachable", (t) => (t.host.state.down = true)],
            // (The person's list of hosts could not be read: that is not a list with nothing in it.)
            ["unreachable", (t) => (t.person.hosts = "unread")],
        ];
        for (const [why, set] of cases) {
            const t = dockOf();
            set(t);
            expect(await t.servers(), why).toEqual({ stun: [], turn: [], why });
        }
    });

    it("asked more than thirty times in an hour the host says `too-often`, and the dock says so", async () => {
        const t = dockOf();
        // (Thirty times signed in anew within the hour: each asks the host, which gives each a credential.)
        for (let n = 0; n < PER_HOUR; ++n) {
            expect((await t.servers()).why).toBeUndefined();
            t.relay.reset();
        }
        expect(await t.servers()).toEqual({ stun: [], turn: [], why: "too-often" });
        expect(t.host.asked.length).toBe(PER_HOUR + 1);
    });

    it("an answer that gave no servers stands for a while: the host is not asked again at once, and is asked once after it", async () => {
        for (const set of [(t: ReturnType<typeof dockOf>) => void (t.host.state.relay = []), (t: ReturnType<typeof dockOf>) => void (t.host.state.down = true), (t: ReturnType<typeof dockOf>) => void (t.host.state.locked = true)]) {
            const t = dockOf();
            set(t);
            const first = await t.servers();
            t.time.pass(HOLD_MS - 1);
            expect(await t.servers()).toEqual(first);
            expect(await t.servers()).toEqual(first);
            expect(t.host.asked.length).toBe(1);
            t.time.pass(1);
            expect(await t.servers()).toEqual(first);
            expect(t.host.asked.length).toBe(2);
        }
        // (The same for an account with no host: its list is not read again at once.)
        const t = dockOf();
        t.person.hosts = [];
        await t.servers();
        t.person.hosts = ["myhost"];
        t.time.pass(HOLD_MS - 1);
        expect(await t.servers()).toEqual({ stun: [], turn: [], why: "no-host" });
        t.time.pass(1);
        expect(await t.servers()).toEqual(givenAt(t.time.now()));
    });

    it("a host that answers again after a refusal is taken at its word", async () => {
        const t = dockOf();
        t.host.state.locked = true;
        expect((await t.servers()).why).toBe("locked");
        t.host.state.locked = false;
        t.time.pass(HOLD_MS);
        expect(await t.servers()).toEqual(givenAt(t.time.now()));
    });
});

describe("an answer that is not one", () => {
    const record = (more: Partial<{ urls: string[]; username: string; credential: string; expires_ms: bigint; refresh_ms: bigint }> = {}) =>
        Ice.encodeChecked({ urls: RELAY, username: "1797003600:alice.home", credential: credentialOf("1797003600:alice.home"), expires_ms: 1_797_003_600_000n, refresh_ms: BigInt(REFRESH_MS), ...more });
    const answered = async (body: Uint8Array) => {
        const t = dockOf();
        t.host.state.instead = { status: 200, state: "", body };
        return { servers: await t.servers(), t };
    };

    it("is `unreadable`, and nothing of it is handed on: bytes that are no record, a record cut short, and each field outside what the wire makes", async () => {
        const whole = record();
        const bad: [string, Uint8Array][] = [
            ["words", words("this host runs a relay, honest")],
            ["nothing", new Uint8Array()],
            // (Cut inside its fixed part. Cut inside its last text it is a record still, with a shorter text: the packing has no length of the whole.)
            ["cut short", whole.slice(0, 20)],
            ["no address", record({ urls: [] })],
            ["nine addresses", record({ urls: Array.from({ length: MAX_URLS + 1 }, (_, n) => `turn:t${n}.host.example:3478`) })],
            ["an address of 201 letters", record({ urls: [`turn:${"h".repeat(MAX_URL + 1 - 5)}`] })],
            ["an address that is not a relay's", record({ urls: ["https://elsewhere.example/"] })],
            ["an address that is only a scheme", record({ urls: ["turn:"] })],
            ["a script for an address", record({ urls: [RELAY[0], "javascript:alert(1)"] })],
            ["an address with a blank in it", record({ urls: ["turn:turn.host.example:3478 turn:other.example:3478"] })],
            ["an address with a line break in it", record({ urls: ["turn:turn.host.example:3478\n"] })],
            ["no name", record({ username: "" })],
            ["a name of 129 letters", record({ username: "n".repeat(MAX_TEXT + 1) })],
            ["a name that is not printable", record({ username: "1797003600:alice.home\u0000" })],
            ["no password", record({ credential: "" })],
            ["a password of 129 letters", record({ credential: "p".repeat(MAX_TEXT + 1) })],
            ["no end", record({ expires_ms: 0n })],
            ["an end no clock reaches", record({ expires_ms: 2n ** 53n })],
            ["a time to ask again no clock reaches", record({ refresh_ms: 2n ** 53n })],
        ];
        for (const [what, body] of bad) {
            const { servers, t } = await answered(body);
            expect(servers, what).toEqual({ stun: [], turn: [], why: "unreadable" });
            // (And it is not kept as servers either.)
            expect(await t.servers(), what).toEqual({ stun: [], turn: [], why: "unreadable" });
        }
    });

    it("at the wire's own bounds it is one: eight addresses of 200 letters, a name and a password of 128", async () => {
        const urls = Array.from({ length: MAX_URLS }, (_, n) => `turn:${String(n).repeat(MAX_URL - 5)}`);
        const { servers } = await answered(record({ urls, username: "n".repeat(MAX_TEXT), credential: "p".repeat(MAX_TEXT), expires_ms: BigInt(Number.MAX_SAFE_INTEGER), refresh_ms: 0n }));
        expect(servers).toEqual({ stun: [], turn: [{ urls, username: "n".repeat(MAX_TEXT), credential: "p".repeat(MAX_TEXT), expires: Math.floor(Number.MAX_SAFE_INTEGER / 1000) }] });
    });

    it("a body larger than an answer can be is not even unpacked", async () => {
        const { servers, t } = await answered(new Uint8Array(MAX_ANSWER + 1));
        expect(servers).toEqual({ stun: [], turn: [], why: "unreadable" });
        expect(t.person.read).toBe(0);
        // (One of exactly that size is unpacked, and is not a record.)
        const most = await answered(new Uint8Array(MAX_ANSWER));
        expect(most.servers).toEqual({ stun: [], turn: [], why: "unreadable" });
        expect(most.t.person.read).toBe(1);
    });

    it("an answer whose status is not a number, whose word is not text or whose body is not bytes is not read as anything the host said", async () => {
        const body = record();
        const not: [string, unknown][] = [
            // (Read loosely this one would say "no relay".)
            ["a status in text", { status: "404", state: "no-relay", body }],
            ["a word that is a number", { status: 404, state: 7, body }],
            ["a body in text", { status: 200, state: "", body: "stun:turn.host.example:3478" }],
            ["a body that is a list", { status: 200, state: "", body: [...body] }],
        ];
        for (const [what, said] of not) {
            const t = dockOf();
            t.host.state.instead = said as HostSaid;
            expect(await t.servers(), what).toEqual({ stun: [], turn: [], why: "unreadable" });
            expect(t.person.read, what).toBe(0);
        }
    });

    it("a record that cannot be unpacked on this device is `unreadable` too, and the next ask is answered", async () => {
        const t = dockOf();
        t.person.codec = false;
        expect(await t.servers()).toEqual({ stun: [], turn: [], why: "unreadable" });
        t.person.codec = true;
        t.time.pass(HOLD_MS);
        expect(await t.servers()).toEqual(givenAt(t.time.now()));
    });

    it("bytes that are no record are read as none, and a record as its five fields", () => {
        for (const not of [words("this host runs a relay, honest"), new Uint8Array(), record().slice(0, 20), new Uint8Array(64)]) expect(iceOf(not)).toBeNull();
        expect(iceOf(record())).toEqual({ urls: RELAY, username: "1797003600:alice.home", credential: credentialOf("1797003600:alice.home"), expires_ms: 1_797_003_600_000n, refresh_ms: BigInt(REFRESH_MS) });
    });

    it("what psio read is taken whole or not at all, whatever handed it over", () => {
        const read = { urls: [...RELAY], username: "1797003600:alice.home", credential: "cGFzc3dvcmQ=", expires_ms: 1_797_003_600_000n, refresh_ms: 600_000n };
        expect(serversOf(read)).toEqual({ stun: [RELAY[0]], turn: [{ urls: [RELAY[1], RELAY[2]], username: read.username, credential: read.credential, expires: 1_797_003_600 }], expires_ms: 1_797_003_600_000, refresh_ms: 600_000 });
        for (const not of [null, undefined, "record", 7, [], { ...read, urls: "turn:turn.host.example:3478" }, { ...read, urls: [7] }, { ...read, username: 7 }, { ...read, credential: null }, { ...read, expires_ms: 1_797_003_600_000 }, { ...read, expires_ms: -1n }, { ...read, refresh_ms: "600000" }, { ...read, refresh_ms: -1n }])
            expect(serversOf(not), JSON.stringify(not, (_, v) => (typeof v === "bigint" ? `${v}n` : v))).toBeNull();
    });

    it("only the door's own 404 `no-relay` says there is no relay", () => {
        expect(refusalOf(404, "no-relay")).toBe("no-relay");
        expect(refusalOf(503, "no-relay-secret")).toBe("no-relay-secret");
        expect(refusalOf(503, "locked")).toBe("locked");
        expect(refusalOf(429, "too-often")).toBe("too-often");
        expect(refusalOf(429, "over-allowance")).toBe("over-allowance");
        for (const [status, word] of [[404, ""], [404, "not-listed"], [200, "no-relay"], [503, "no-relay"], [429, "locked"], [503, "catching-up"], [401, ""], [403, "too-many-apps"], [500, ""]] as const) expect(refusalOf(status, word), `${status} ${word}`).toBe("refused");
    });
});

describe("the person's own servers", () => {
    const OWN: Servers = { stun: ["stun:own.example:3478"], turn: [{ urls: "turn:own.example:3478", username: "me", credential: "mine", expires: 1_900_000_000 }] };

    it("the join keeps both: what the host gave, then what the person configured", () => {
        const host = givenAt(1_797_000_000_000);
        expect(joined(host, OWN)).toEqual({ stun: [...host.stun, ...OWN.stun], turn: [...host.turn, ...OWN.turn] });
        expect(joined(host, { stun: [], turn: [] })).toEqual(host);
        // (Why the host gave none is about the host: it stays beside the person's own.)
        expect(joined({ stun: [], turn: [], why: "no-relay" }, OWN)).toEqual({ ...OWN, why: "no-relay" });
        expect(joined({ stun: [], turn: [], why: "no-host" }, { stun: [], turn: [] })).toEqual({ stun: [], turn: [], why: "no-host" });
    });

    it("are handed to an app with the host's, and without them where the host gave none; as they are when the app asks", async () => {
        const t = dockOf();
        const t0 = t.time.now();
        t.person.own = OWN;
        const host = givenAt(t0);
        expect(await t.servers()).toEqual({ stun: [...host.stun, ...OWN.stun], turn: [...host.turn, ...OWN.turn] });
        // (Changed in the settings: the next ask has it, with the credential that was kept.)
        t.person.own = { stun: [], turn: [] };
        expect(await t.servers()).toEqual(host);
        expect(t.host.asked.length).toBe(1);
        const none = dockOf();
        none.person.hosts = [];
        none.person.own = OWN;
        expect(await none.servers()).toEqual({ ...OWN, why: "no-host" });
        const late = dockOf();
        late.person.own = OWN;
        late.host.state.gate = new Promise<void>(() => undefined);
        let got: unknown;
        void late.servers().then((servers) => (got = servers));
        late.time.pass(WAIT_MS);
        await settle();
        expect(got).toEqual({ ...OWN, why: "unreachable" });
    });
});

describe("another account", () => {
    it("is handed nothing of the last one's: its own host is asked, for it", async () => {
        const t = dockOf();
        const t0 = t.time.now();
        const alice = await t.servers();
        expect(alice.turn[0].username).toBe(`${Math.floor((t0 + ICE_MS) / 1000)}:alice.home`);
        // (The dock is told when the account changes; and even if it were not, what is kept is one account's.)
        for (const told of [true, false]) {
            if (told) t.relay.reset();
            t.person.account = "bob";
            const bob = await t.servers();
            expect(bob).toEqual(givenAt(t0, "bob"));
            t.person.account = "alice";
            if (told) t.relay.reset();
            await t.servers();
        }
        expect(t.host.asked.map((a) => a.account)).toEqual(["alice", "bob", "alice", "bob", "alice"]);
    });

    it("the same account, signed out and in again while its host was being asked, has its host asked anew", async () => {
        const t = dockOf();
        const t0 = t.time.now();
        let open: () => void = () => undefined;
        t.host.state.gate = new Promise<void>((go) => (open = go));
        let before: unknown;
        void t.servers().then((servers) => (before = servers));
        await settle();
        t.relay.reset();
        t.host.state.gate = undefined;
        const after = t.servers();
        open();
        expect(await after).toEqual(givenAt(t0));
        expect(before).toEqual({ stun: [], turn: [], why: "unreachable" });
        expect(t.host.asked.length).toBe(2);
        // (And what is kept is the answer to the question asked after.)
        expect(await t.servers()).toEqual(givenAt(t0));
        expect(t.host.asked.length).toBe(2);
    });

    it("what was still on its way for the last one is handed to nobody and kept for nobody", async () => {
        const t = dockOf();
        let open: () => void = () => undefined;
        t.host.state.gate = new Promise<void>((go) => (open = go));
        let got: unknown;
        void t.servers().then((servers) => (got = servers));
        await settle();
        // Alice signs out while her host is being asked; Bob signs in.
        t.relay.reset();
        t.person.account = "bob";
        t.host.state.gate = undefined;
        open();
        await settle();
        expect(got).toEqual({ stun: [], turn: [], why: "unreachable" });
        expect(await t.servers()).toEqual(givenAt(t.time.now(), "bob"));
        expect(t.host.asked.map((a) => a.account)).toEqual(["alice", "bob"]);
        expect(t.time.waiting()).toBe(0);
    });
});
