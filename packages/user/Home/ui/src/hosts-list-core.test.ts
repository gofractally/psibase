// A LIST OF SERVERS AN APP WANTS TO CONTACT, ASKED ONCE (hosts-list-core.ts): what is a list, the one look-up for all
// of it, and what an answer on the sheet keeps. Each test names what it holds; each assertion is held against a fault
// planted in the rule.
import { describe, expect, it } from "vitest";

import { ANSWER_HOLD_MS, type HostQuestion, isHostDomain } from "./hosts-core";
import { type ListDeps, type ListOutcome, type ListQuestion, type ListSaid, type ListUp, MAX_LIST, hostListLookUp, hostListPress, hostListSettle, listKept, listOf, listUnanswered } from "./hosts-list-core";

describe("a list of servers: what an app may hand in", () => {
    const eight = ["a1.example", "a2.example", "a3.example", "a4.example", "a5.example", "a6.example", "a7.example", "a8.example"];
    it("one to eight hosts, in the order the app named them, a port with a host that has one", () => {
        expect(listOf(["b.example", "a.example:8443", "c.example"])).toEqual(["b.example", "a.example:8443", "c.example"]);
        expect(MAX_LIST).toBe(8);
        expect(listOf(eight)).toEqual(eight);
        expect(listOf(["a.example"])).toEqual(["a.example"]);
    });
    it("NINE IS NO LIST, and the call fails", () => {
        expect(listOf([...eight, "a9.example"])).toBeUndefined();
    });
    it("none is no list", () => {
        expect(listOf([])).toBeUndefined();
    });
    it("a host named twice is no list", () => {
        expect(listOf(["a.example", "b.example", "a.example"])).toBeUndefined();
    });
    it.each([["A.example"], ["a.example/path"], ["user@a.example"], ["localhost"], ["https://a.example"], ["a.example:"], [""]])("a text that has not the form of a host is no list: %j", (bad) => {
        expect(listOf(["a.example", bad])).toBeUndefined();
    });
    it.each([[7], [null], [["b.example"]]])("what is no text is no host, and no list: %j", (bad) => {
        expect(listOf(["a.example", bad])).toBeUndefined();
    });
    it("what is not a list at all is none", () => {
        expect(listOf({ 0: "a.example", length: 1 })).toBeUndefined();
    });
    it("a host that has the form and may never be asked about does not spoil the list: it is answered no by the look-up", () => {
        const withNever = ["node.localhost:8545", "10.0.0.1:8545", "x-files.d.example:8443", "a.example:65536", "a.example"];
        expect(listOf(withNever)).toEqual(withNever);
    });
    it("the list handed on is the dock's own: the app's list changed afterwards changes nothing", () => {
        const given = ["a.example", "b.example"];
        const taken = listOf(given);
        given.reverse();
        expect(taken).toEqual(["a.example", "b.example"]);
    });
});

describe("a list of servers: the dock's look-up, from the app's ask to the sheet", () => {
    const here = { host: "home.psinet.example" };
    const [PORTED, OTHERS, OWN, HAS, HAS_TOO] = ["btc.example.org:8332", "kumo.example", "nordhost.example", "eth.already.example", "rpc.already.example:8545"];
    const rowOf: Record<string, HostQuestion> = {
        [PORTED]: { kind: "contact", host: PORTED, claimants: [] },
        [OTHERS]: { kind: "contact", host: OTHERS, claimants: ["otherhost"] },
        [OWN]: { kind: "files", host: OWN, claimants: ["nordhost"] },
    };
    type State = { who: string | undefined; front: string | undefined; asking: boolean; looking: boolean; answered: number | undefined; lines: { app: string; via: string; host: string; at: number; refused?: true }[] | undefined; registry: Record<string, string[]> | undefined; unread: string[]; mine: string[] | undefined };
    const line = (host: string) => ({ app: "wallet", via: "wallet", host, at: 5 });
    /** The line the person said "Don't allow" to, as the supervisor's list has it. */
    const refused = (host: string) => ({ ...line(host), refused: true as const });
    /**
     * A dock as the look-up sees it: alice signed in, the wallet in front, no question up, two hosts that have their
     * line at the supervisor and none refused, and a registry in which the account's own host registered one domain and somebody else's
     * host another. `meanwhile`: what happens while the registry is being read. `unread`: names the registry cannot
     * be read for.
     */
    const dock = (over: Partial<State> = {}, meanwhile: (state: State) => void = () => undefined) => {
        const state: State = { who: "alice", front: "wallet", asking: false, looking: false, answered: undefined, lines: [line(HAS), line(HAS_TOO)], registry: { "nordhost.example": ["nordhost"], "kumo.example": ["otherhost"] }, unread: [], mine: ["nordhost"], ...over };
        const read: string[] = [];
        const asked: ListQuestion[] = [];
        const whileRead: boolean[] = [];
        const deps: ListDeps = {
            lines: async () => state.lines,
            claimants: async (name) => {
                read.push(`claimants ${name}`);
                whileRead.push(state.looking);
                meanwhile(state);
                if (!state.registry || !isHostDomain(name) || state.unread.includes(name)) throw new Error("no answer");
                return state.registry[name] ?? [];
            },
            myHosts: async () => {
                read.push("myHosts");
                whileRead.push(state.looking);
                if (!state.mine) throw new Error("no answer");
                return state.mine;
            },
            now: () => ({ who: state.who, front: state.front, asking: state.asking, looking: state.looking, answered: state.answered }),
            looking: (on) => void (state.looking = on),
            asks: (question) => void (asked.push(question), (state.asking = true)),
            where: here,
        };
        const ask = (hosts: string[], how: Partial<{ ask: boolean; pressed: boolean; at: number }> = {}): Promise<ListOutcome> => hostListLookUp({ app: "wallet", hosts, ask: true, pressed: true, at: 1_000_000, as: "alice", ...how }, deps);
        return { state, read, asked, whileRead, ask };
    };
    const stands = (...allowed: boolean[]): ListOutcome => ({ answer: "answered", allowed });

    it("every host that needs the person is a row, IN THE ORDER ASKED, each as the question about one host has it", async () => {
        const t = dock();
        expect(await t.ask([PORTED, OWN, OTHERS])).toEqual({ answer: "asked" });
        expect(t.asked).toEqual([{ hosts: [PORTED, OWN, OTHERS], before: [undefined, undefined, undefined], rows: [rowOf[PORTED], rowOf[OWN], rowOf[OTHERS]] }]);
    });
    it("A HOST THAT HAS ITS LINE ALREADY is allowed and has no row: only the others are asked about", async () => {
        const t = dock();
        await t.ask([HAS, PORTED, HAS_TOO, OTHERS]);
        expect(t.asked).toEqual([{ hosts: [HAS, PORTED, HAS_TOO, OTHERS], before: [true, undefined, true, undefined], rows: [rowOf[PORTED], rowOf[OTHERS]] }]);
    });
    it("and nothing of the registry is read about it", async () => {
        const t = dock();
        await t.ask([HAS, PORTED, HAS_TOO]);
        expect(t.read).toEqual(["claimants btc.example.org"]);
    });
    it.each([["node.localhost:8545"], ["10.0.0.1:8545"], ["x-files.d.example:8443"], ["btc.example.org:65536"], ["btc.example.org:0"]])("A HOST THAT MAY NEVER BE ASKED ABOUT is answered no and has no row: %s", async (never) => {
        const t = dock();
        await t.ask([never, PORTED]);
        expect(t.asked).toEqual([{ hosts: [never, PORTED], before: [false, undefined], rows: [rowOf[PORTED]] }]);
    });
    it("nothing is read about such a host, and a line that stands for it does not allow it", async () => {
        const t = dock({ lines: [line("node.localhost:8545")] });
        expect([await t.ask(["node.localhost:8545", "10.0.0.1:8545"]), t.read, t.asked]).toEqual([stands(false, false), [], []]);
    });
    it("A HOST KEPT AS \"Don't allow\" (its line is on the supervisor's list, refused) is answered no, has no row, and is not read about", async () => {
        const t = dock({ lines: [refused(OTHERS)] });
        await t.ask([OTHERS, PORTED]);
        expect([t.asked, t.read]).toEqual([[{ hosts: [OTHERS, PORTED], before: [false, undefined], rows: [rowOf[PORTED]] }], ["claimants btc.example.org"]]);
    });
    it("so is the person's own host after \"Don't allow\": that line is `x-files.<domain>`, refused", async () => {
        const t = dock({ lines: [refused("x-files.nordhost.example")] });
        await t.ask([OWN, PORTED]);
        expect([t.asked, t.read]).toEqual([[{ hosts: [OWN, PORTED], before: [false, undefined], rows: [rowOf[PORTED]] }], ["claimants btc.example.org"]]);
    });
    it("(a refusal is for the host as written: another port of it, another plugin's refused line, and another app's, are asked about)", async () => {
        const t = dock({ lines: [refused("btc.example.org"), { ...refused(PORTED), via: "bridge" }, { ...refused(PORTED), app: "chat", via: "chat" }] });
        await t.ask([PORTED]);
        expect(t.asked[0]?.rows).toEqual([rowOf[PORTED]]);
    });
    it("NO ROW IS LEFT: no sheet, and each host's answer stands, in the order asked", async () => {
        const t = dock({ lines: [line(HAS), line(HAS_TOO), refused(OTHERS)] });
        expect([await t.ask([OTHERS, HAS, "10.0.0.1:8545", HAS_TOO]), t.asked, t.read]).toEqual([stands(false, true, false, true), [], []]);
    });

    // THE GUARDS OF THE QUESTION ABOUT ONE HOST, FOR THE LIST AS A WHOLE: nobody is asked, nothing of the registry is
    // read, and a host that has its line is allowed all the same.
    const guarded = async (over: Partial<State>, how: Partial<{ ask: boolean; pressed: boolean; at: number }> = {}) => {
        const t = dock(over);
        return [await t.ask([PORTED, HAS, OTHERS], how), t.asked, t.read];
    };
    const NOBODY_ASKED = [stands(false, true, false), [], []];
    it("not for an app that is not in front", async () => {
        expect(await guarded({ front: "chat" })).toEqual(NOBODY_ASKED);
    });
    it("not while the dock's own page is in front", async () => {
        expect(await guarded({ front: undefined })).toEqual(NOBODY_ASKED);
    });
    it("NOT WITHOUT THE PERSON'S PRESS a moment ago", async () => {
        expect(await guarded({}, { pressed: false })).toEqual(NOBODY_ASKED);
    });
    it("not where the app only asks what is allowed now (`ask: false`): the answers are what is kept", async () => {
        expect(await guarded({}, { ask: false })).toEqual(NOBODY_ASKED);
    });
    it("NOT WHILE ANOTHER QUESTION IS UP: no second sheet over an open one", async () => {
        expect(await guarded({ asking: true })).toEqual(NOBODY_ASKED);
    });
    it("not while the registry is being read for another question", async () => {
        expect(await guarded({ looking: true })).toEqual(NOBODY_ASKED);
    });
    it("a list the supervisor does not give allows nothing: where the guards ask nobody, every host is answered no", async () => {
        expect(await guarded({ lines: undefined }, { pressed: false })).toEqual([stands(false, false, false), [], []]);
        const t = dock({ lines: undefined });
        expect([await t.ask(["10.0.0.1:8545"]), t.asked, t.read]).toEqual([stands(false), [], []]);
    });
    it("AND NOBODY IS ASKED BY IT: whether the person said \"Don't allow\" is not known, so where the sheet would have come the list fails, with nothing read of the registry", async () => {
        const t = dock({ lines: undefined });
        expect([await t.ask([PORTED, HAS, OTHERS]), t.asked, t.read, t.state.looking]).toEqual([{ answer: "failed" }, [], [], false]);
    });

    // THE HOLD AFTER AN ANSWER (hosts-core.ts `ANSWER_HOLD_MS`): a press on the dock's own answer is no press for the
    // next question.
    it("IN THE HOLD AFTER AN ANSWER an ask is answered as one with no press is: no sheet, and a host that has its line is still allowed", async () => {
        expect(await guarded({ answered: 1_000_000 - 1 })).toEqual(NOBODY_ASKED);
        expect(await guarded({ answered: 1_000_000 - (ANSWER_HOLD_MS - 1) })).toEqual(NOBODY_ASKED);
    });
    it("once the hold is over a press counts again, and the sheet is put", async () => {
        const t = dock({ answered: 1_000_000 - ANSWER_HOLD_MS });
        expect([await t.ask([PORTED, HAS, OTHERS]), t.asked.length]).toEqual([{ answer: "asked" }, 1]);
    });
    it("the hold is longer than a browser counts a press: more than five seconds", () => {
        expect(ANSWER_HOLD_MS).toBeGreaterThan(5_000);
    });

    // THE REGISTRY IS READ ONCE FOR THE LIST.
    it("each NAME is read once, however many hosts have it, in the order asked; and the account's own list once", async () => {
        const t = dock();
        await t.ask(["btc.example.org:8332", OWN, "btc.example.org:8333", "btc.example.org", OTHERS]);
        expect(t.read).toEqual(["claimants btc.example.org", "claimants nordhost.example", "claimants kumo.example", "myHosts"]);
    });
    it("the account's own list is not read where no host of the list could be the person's own", async () => {
        const t = dock({ mine: undefined });
        expect([await t.ask([PORTED, "kumo.example:8443"]), t.read]).toEqual([{ answer: "asked" }, ["claimants btc.example.org", "claimants kumo.example"]]);
    });
    it("while the registry is read the dock is busy, and it is not once the sheet is up", async () => {
        const t = dock();
        await t.ask([PORTED, OWN]);
        expect([t.whileRead, t.state.looking]).toEqual([[true, true, true], false]);
    });
    it("A REGISTRY THAT CANNOT BE READ FAILS THE WHOLE LIST: nobody is asked about a part of it, and the dock is not left busy", async () => {
        const t = dock({ unread: ["kumo.example"] });
        expect([await t.ask([PORTED, OTHERS, OWN]), t.asked, t.state.looking]).toEqual([{ answer: "failed" }, [], false]);
    });
    it("(what could not be read is not asked for again: the rest of the list is not read)", async () => {
        const t = dock({ unread: ["kumo.example"] });
        await t.ask([PORTED, OTHERS, OWN]);
        expect(t.read).toEqual(["claimants btc.example.org", "claimants kumo.example"]);
    });
    it("the account's own list cannot be read, for a registered name: the same", async () => {
        const t = dock({ mine: undefined });
        expect([await t.ask([PORTED, OWN]), t.asked, t.state.looking]).toEqual([{ answer: "failed" }, [], false]);
    });

    // AS THINGS ARE WHEN THE REGISTRY HAS ANSWERED.
    it("the account changed while the supervisor's list was read: the app that asked is told nothing, and nothing is read", async () => {
        const t = dock();
        t.state.who = "bob";
        expect([await t.ask([PORTED, HAS]), t.read, t.asked]).toEqual([{ answer: "silent" }, [], []]);
    });
    it.each([
        ["the account changed", (state: State) => void (state.who = "bob")],
        ["another app came to the front", (state: State) => void (state.front = "chat")],
        ["another question came up", (state: State) => void (state.asking = true)],
    ])("while the registry was read %s: nobody is asked, and what needed nobody stands", async (_what, meanwhile) => {
        const t = dock({}, meanwhile);
        expect([await t.ask([PORTED, HAS]), t.asked]).toEqual([stands(false, true), []]);
    });
    it("WHAT THE REGISTRY'S ANSWER REFUSES has no row and is answered no; the rest is asked about", async () => {
        const t = dock();
        await t.ask(["chat.psinet.example", PORTED, "node.localhost"]);
        expect(t.asked).toEqual([{ hosts: ["chat.psinet.example", PORTED, "node.localhost"], before: [false, undefined, false], rows: [rowOf[PORTED]] }]);
    });
    it("and where it refuses all that was left, there is no sheet", async () => {
        const t = dock();
        expect([await t.ask(["chat.psinet.example", HAS]), t.asked]).toEqual([stands(false, true), []]);
    });
});

describe("a list of servers: what an answer on the sheet keeps", () => {
    const [HAS, B, NEVER, D, E] = ["eth.already.example", "btc.example.org:8332", "10.0.0.1:8545", "nordhost.example", "kumo.example"];
    const rows: HostQuestion[] = [
        { kind: "contact", host: B, claimants: [] },
        { kind: "files", host: D, claimants: ["nordhost"] },
        { kind: "contact", host: E, claimants: ["otherhost"] },
    ];
    const question: ListQuestion = { hosts: [HAS, B, NEVER, D, E], before: [true, undefined, false, undefined, undefined], rows };
    /** What keeping an answer did: every call, in order, and the most lines that were being written at one time. */
    const keeps = (unwritten: string[] = []) => {
        const did: string[] = [];
        let writing = 0;
        let most = 0;
        return {
            did,
            most: () => most,
            deps: {
                add: async (host: string) => {
                    did.push(`add ${host}`);
                    most = Math.max(most, ++writing);
                    await Promise.resolve();
                    writing--;
                    return !unwritten.includes(host);
                },
                refuse: async (host: string) => {
                    did.push(`refuse ${host}`);
                    most = Math.max(most, ++writing);
                    await Promise.resolve();
                    writing--;
                    return !unwritten.includes(host);
                },
                down: () => void did.push("down"),
            },
        };
    };
    const settle = async (said: ListSaid, unwritten?: string[]) => {
        const k = keeps(unwritten);
        return [await hostListSettle(question, said, k.deps), k.did];
    };

    it("ALLOW: every ticked host is written, and no host that was not ticked", () => {
        expect(listKept(question, { allow: [B, E] }).write).toEqual([rows[0], rows[2]]);
    });
    it("ALLOW: every host that was NOT ticked is kept as \"Don't allow\", for exactly that host; no ticked one is", () => {
        expect(listKept(question, { allow: [B, E] }).refuse).toEqual([rows[1]]);
    });
    it("ALLOW with every row ticked refuses nothing", () => {
        expect(listKept(question, { allow: [B, D, E] })).toEqual({ write: rows, refuse: [] });
    });
    it("DON'T ALLOW: every row is kept as \"Don't allow\", and nothing is written", () => {
        expect(listKept(question, "deny")).toEqual({ write: [], refuse: rows });
    });
    it("CLOSED (Escape, the x): NOTHING IS KEPT, of any row", () => {
        expect(listKept(question, "close")).toEqual({ write: [], refuse: [] });
    });

    it("each ticked host is its OWN line: for a server the host as shown, its port with it; for the person's own host `x-files.<domain>`", async () => {
        expect((await settle({ allow: [B, D] }))[1]).toEqual(["refuse kumo.example", "add btc.example.org:8332", "add x-files.nordhost.example"]);
    });
    it("each host NOT ticked is its OWN line too, written REFUSED in the same place: a server as shown, the person's own host `x-files.<domain>`", async () => {
        expect((await settle({ allow: [E] }))[1]).toEqual(["refuse btc.example.org:8332", "refuse x-files.nordhost.example", "add kumo.example"]);
    });
    it("the lines are written one after the other", async () => {
        const k = keeps();
        await hostListSettle(question, { allow: [B, D, E] }, k.deps);
        expect(k.most()).toBe(1);
    });
    it("the refused ones too, and a refused and an allowed one never at one time", async () => {
        const [all, mixed] = [keeps(), keeps()];
        await hostListSettle(question, "deny", all.deps);
        await hostListSettle(question, { allow: [B] }, mixed.deps);
        expect([all.most(), mixed.most()]).toEqual([1, 1]);
    });
    it("a refusal the supervisor did not write changes no answer, and the rest is written all the same", async () => {
        expect(await settle({ allow: [B] }, ["x-files.nordhost.example"])).toEqual([[true, true, false, false, false], ["refuse x-files.nordhost.example", "refuse kumo.example", "add btc.example.org:8332"]]);
    });
    it("ONE ANSWER FOR EACH HOST, IN THE ORDER ASKED: what needed nobody keeps its answer, a ticked row is allowed, one not ticked is not", async () => {
        expect((await settle({ allow: [B, E] }))[0]).toEqual([true, true, false, false, true]);
    });
    it("a row whose line the supervisor did not write is not allowed", async () => {
        expect((await settle({ allow: [B, D, E] }, ["x-files.nordhost.example"]))[0]).toEqual([true, true, false, false, true]);
    });
    it("don't allow, and closed: every row is answered no, and what needed nobody keeps its answer", async () => {
        expect([await settle("deny"), await settle("close")]).toEqual([
            [[true, false, false, false, false], ["refuse btc.example.org:8332", "refuse x-files.nordhost.example", "refuse kumo.example"]],
            [[true, false, false, false, false], []],
        ]);
    });
    it("where nobody answered (the question went with its account or its app): every row is a no", () => {
        expect(listUnanswered(question)).toEqual([true, false, false, false, false]);
    });

    // A PRESS ON THE SHEET.
    const up: ListUp = { ...question, app: "wallet", id: 7, since: 10_000, as: "alice" };
    const press = async (said: ListSaid, at: Partial<{ who: string | undefined; now: number }> = {}, of: ListUp | null = up) => {
        const k = keeps();
        const settled = hostListPress(of ?? undefined, said, { who: "alice", now: 10_000 + 1_200, holdMs: 1_200, ...at }, k.deps);
        return [settled === undefined ? "the sheet stays" : await settled, k.did];
    };
    it("FOR A MOMENT AFTER THE SHEET APPEARS \"Allow\" takes no press: the sheet stays and nothing is kept", async () => {
        expect(await press({ allow: [B] }, { now: 10_000 + 1_199 })).toEqual(["the sheet stays", []]);
    });
    it("nor does \"Don't allow\"", async () => {
        expect(await press("deny", { now: 10_000 + 1_199 })).toEqual(["the sheet stays", []]);
    });
    it("after that moment \"Allow\" is taken: the sheet goes BEFORE anything is kept, then the refusals and the lines", async () => {
        expect(await press({ allow: [B] })).toEqual([[true, true, false, false, false], ["down", "refuse x-files.nordhost.example", "refuse kumo.example", "add btc.example.org:8332"]]);
    });
    it("and \"Don't allow\" is", async () => {
        expect(await press("deny")).toEqual([[true, false, false, false, false], ["down", "refuse btc.example.org:8332", "refuse x-files.nordhost.example", "refuse kumo.example"]]);
    });
    it("CLOSING IT is taken at any moment, also while the answers are held: the sheet goes and NOTHING IS KEPT", async () => {
        expect(await press("close", { now: 10_000 + 1 })).toEqual([[true, false, false, false, false], ["down"]]);
    });
    it("\"ALLOW\" WITH NO ROW TICKED does nothing: the sheet stays, and nothing is kept as \"Don't allow\"", async () => {
        expect(await press({ allow: [] })).toEqual(["the sheet stays", []]);
    });
    it("(a tick for what is no row of the sheet is no tick)", async () => {
        expect(await press({ allow: [HAS, NEVER, "other.example"] })).toEqual(["the sheet stays", []]);
    });
    it("a press for another account than the one asked: the sheet goes, nobody refused and nobody allowed", async () => {
        expect([await press({ allow: [B, D, E] }, { who: "bob" }), await press("deny", { who: undefined })]).toEqual([
            [[true, false, false, false, false], ["down"]],
            [[true, false, false, false, false], ["down"]],
        ]);
    });
    it("no sheet is up: a press is nothing, a close too", async () => {
        expect([await press("close", {}, null), await press("deny", {}, null)]).toEqual([
            ["the sheet stays", []],
            ["the sheet stays", []],
        ]);
    });
});
