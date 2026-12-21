// THE SUPERVISOR'S LIST OF OUTSIDE HOSTS AS SETTINGS SHOWS IT (hosts-lines.ts): when it is read, and that a line the
// dock itself wrote or took back is in what Settings draws AT ONCE, with no read between. HOW THE DOCK'S PAGE USES
// THE RULE (main.ts) no test loads: it is held in a browser, on a node, by e2e/outside-hosts-node.mjs (its header
// says which steps, and which planted fault of the built page turned each red).
// (This file imports the rule and nothing else of the dock's: hosts-lines.faults.mjs runs it beside copies of the rule.)
import { describe, expect, it } from "vitest";

import { type Lines, NO_LINES, linesAsked, linesRead, linesWanted, linesWith, linesWithout } from "./hosts-lines";

const line = (app: string, host: string, via = app, at = 1) => ({ app, via, host, at });
/** The dock's apps, in the dock's order (not the alphabet's). */
const APPS = ["tokens", "chat", "bridge"];
/** The list as a read for alice left it. */
const read = (lines: ReturnType<typeof line>[], apps = APPS.length): Lines => {
    const asked = linesAsked(NO_LINES, "alice", apps);
    return linesRead(asked, asked, lines).kept;
};
const hosts = (kept: Lines) => kept.lines.map((l) => `${l.app}${l.via === l.app ? "" : `/${l.via}`} ${l.host}`);

describe("when the supervisor's list is read for Settings", () => {
    it("before any read; for another account than it was read for; for another number of apps: it is wanted. Read for this account and these apps: it is not", () => {
        expect(linesWanted(NO_LINES, "alice", 3)).toBe(true);
        const kept = read([line("chat", "a.example")]);
        expect(linesWanted(kept, "alice", 3)).toBe(false);
        expect(linesWanted(kept, "bob", 3)).toBe(true);
        expect(linesWanted(kept, "alice", 4)).toBe(true);
        // (Once asked for, it is not asked for again while the answer is on its way.)
        expect(linesWanted(linesAsked(NO_LINES, "alice", 3), "alice", 3)).toBe(false);
    });

    it("while a read for the same account is under way the lines of before stay; another account's are not shown for a moment", () => {
        const kept = read([line("chat", "a.example")]);
        expect(hosts(linesAsked(kept, "alice", 4))).toEqual(["chat a.example"]);
        expect(linesAsked(kept, "bob", 3)).toEqual({ as: "bob", apps: 3, lines: [], wrote: 0 });
    });

    it("a read's answer is the list, as it came", () => {
        const kept = read([line("chat", "a.example")]);
        const asked = linesAsked(kept, "alice", 4);
        expect(linesRead(asked, asked, [line("tokens", "t.example"), line("chat", "b.example")])).toEqual({ kept: { as: "alice", apps: 4, lines: [line("tokens", "t.example"), line("chat", "b.example")], wrote: 0 }, again: false });
    });

    it("an answer that comes after the account changed is not taken, and nothing is read again for it", () => {
        const asked = linesAsked(NO_LINES, "alice", 3);
        const bobs = linesAsked(asked, "bob", 3);
        expect(linesRead(bobs, asked, [line("chat", "a.example")])).toEqual({ kept: bobs, again: false });
    });
});

describe("a line the dock itself wrote or took back", () => {
    it("WRITTEN (\"Allow\", in the bar or on the sheet): it is in what Settings draws at once, with no read", () => {
        const kept = linesWith(read([]), "alice", line("chat", "a.example:8443", "chat", 7), APPS);
        expect(kept.lines).toEqual([line("chat", "a.example:8443", "chat", 7)]);
        expect(linesWanted(kept, "alice", 3)).toBe(false);
    });

    it("it stands where a read would have put it: by the dock's order of its apps, then the plugin, then the host", () => {
        let kept = read([line("tokens", "t.example"), line("chat", "b.example"), line("chat", "b.example", "relay"), line("bridge", "a.example")]);
        for (const one of [line("chat", "a.example"), line("chat", "c.example"), line("tokens", "a.example"), line("bridge", "a.example:8443"), line("chat", "a.example", "relay")]) kept = linesWith(kept, "alice", one, APPS);
        expect(hosts(kept)).toEqual(["tokens a.example", "tokens t.example", "chat a.example", "chat b.example", "chat c.example", "chat/relay a.example", "chat/relay b.example", "bridge a.example", "bridge a.example:8443"]);
    });

    it("written again, the list is as it was: no line stands twice, and the one that was there keeps its time", () => {
        const kept = read([line("chat", "a.example", "chat", 3)]);
        expect(linesWith(kept, "alice", line("chat", "a.example", "chat", 9), APPS).lines).toEqual([line("chat", "a.example", "chat", 3)]);
    });

    it("TAKEN BACK (\"Remove\"): that line is gone at once, and no other: not the same host at another port, of another app, or through another plugin", () => {
        const kept = read([line("tokens", "a.example"), line("chat", "a.example"), line("chat", "a.example:8443"), line("chat", "a.example", "relay")]);
        const after = linesWithout(kept, "alice", { app: "chat", via: "chat", host: "a.example" });
        expect(hosts(after)).toEqual(["tokens a.example", "chat a.example:8443", "chat/relay a.example"]);
        expect(linesWanted(after, "alice", 3)).toBe(false);
    });

    it("for another account than the list was read for (the account changed while the supervisor answered): nothing changes", () => {
        const kept = read([line("chat", "a.example")]);
        expect(linesWith(kept, "bob", line("chat", "b.example"), APPS)).toBe(kept);
        expect(linesWithout(kept, "bob", { app: "chat", via: "chat", host: "a.example" })).toBe(kept);
        // (Nothing read yet for the account: nothing to add to; the first read brings the line.)
        expect(linesWith(NO_LINES, "alice", line("chat", "b.example"), APPS)).toBe(NO_LINES);
    });

    it("A READ THAT BEGAN BEFORE IT is not taken (it may or may not hold the line), and is made again", () => {
        const before = read([line("chat", "a.example")]);
        const asked = linesAsked(before, "alice", 4);
        const wrote = linesWith(asked, "alice", line("chat", "b.example"), APPS);
        expect(linesRead(wrote, asked, [line("chat", "a.example")])).toEqual({ kept: wrote, again: true });
        const took = linesWithout(asked, "alice", { app: "chat", via: "chat", host: "a.example" });
        expect(linesRead(took, asked, [line("chat", "a.example")])).toEqual({ kept: took, again: true });
        // (The read made again began after it: taken.)
        const again = linesAsked(wrote, "alice", 4);
        expect(linesRead(again, again, [line("chat", "a.example"), line("chat", "b.example")]).again).toBe(false);
    });

    it("AS THE WALK DOES IT: a line read, taken back, then two written from a sheet: Settings holds exactly those two, with no read after the first", () => {
        let kept = read([line("chat", "s.example:8653")]);
        kept = linesWithout(kept, "alice", { app: "chat", via: "chat", host: "s.example:8653" });
        expect(hosts(kept)).toEqual([]);
        kept = linesWith(kept, "alice", line("chat", "s.example:8653"), APPS);
        kept = linesWith(kept, "alice", line("chat", "www.s.example:8653"), APPS);
        expect(hosts(kept)).toEqual(["chat s.example:8653", "chat www.s.example:8653"]);
        expect(linesWanted(kept, "alice", 3)).toBe(false);
    });
});
