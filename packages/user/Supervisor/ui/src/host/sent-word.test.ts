// @vitest-environment node
// THE WORD TO THE DOCK THAT A TRANSACTION IS HANDED TO THE NETWORK (sent-word.ts): which window is handed it, at
// which origin, and what it holds. The window's facts are given: no browser is needed. (That the seam says it, once
// for each push and whatever the log can do: signed-log.test.ts.)
import { describe, expect, it } from "vitest";

import { SENT_WORD, type SentFrom, saySent } from "./sent-word";

const SUPERVISOR = "https://supervisor.psibase.example";
const HOME = "https://home.psibase.example";
const TOKENS = "https://tokens.psibase.example";
const CHAT = "https://chat.psibase.example";

/** A window that keeps what is posted to it, and with which target. */
const windowOf = (name: string) => {
    const posted: { message: unknown; target: string }[] = [];
    return { name, posted, postMessage: (message: unknown, target: string) => void posted.push({ message, target }) };
};

/**
 * A frame of the supervisor's under `above`: its ancestors' origins as the browser lists them, the nearest first
 * (undefined: this browser lists none). `levels`: how many windows stand above it. The window just above it and the
 * one at the top are two windows wherever there are two levels.
 */
const frame = (above: string[] | undefined, levels = above?.length ?? 1) => {
    const top = windowOf("the top");
    const parent = levels > 1 ? windowOf("the page just above") : top;
    const own = { ...windowOf("the frame"), top, parent, location: above ? { ancestorOrigins: above } : {}, origin: SUPERVISOR };
    return { from: own as SentFrom, own, top, parent };
};

describe("the word is handed to the dock at the top, and to nobody else", () => {
    it("ONE LEVEL UNDER THE DOCK (the dock's own host frame): posted once, to the top, with the dock's origin as the target", () => {
        const f = frame([HOME]);
        expect(saySent({}, f.from)).toBe(true);
        expect(f.top.posted).toEqual([{ message: { type: SENT_WORD }, target: HOME }]);
        expect(f.own.posted).toEqual([]);
    });
    it("TWO LEVELS UNDER (the frame of an app's page the dock shows): posted to the TOP, and the page just above is handed nothing", () => {
        const f = frame([TOKENS, HOME]);
        expect(saySent({}, f.from)).toBe(true);
        expect(f.top.posted).toEqual([{ message: { type: SENT_WORD }, target: HOME }]);
        expect(f.parent.posted).toEqual([]);
    });
    it("THE TOP IS NOT THE DOCK'S: nothing is posted to any window", () => {
        const tops: [string, string[]][] = [
            ["an app's page at its own address", [TOKENS]],
            ["a page of the supervisor's own", [SUPERVISOR]],
            ["an app's page under another app's", [TOKENS, CHAT]],
            ["the dock's page under an app's", [HOME, CHAT]],
            ["the dock of another network", ["https://home.other.example"]],
            ["the dock's name in another scheme", ["http://home.psibase.example"]],
        ];
        for (const [what, above] of tops) {
            const f = frame(above);
            expect(saySent({}, f.from), what).toBe(false);
            expect([...f.top.posted, ...f.parent.posted, ...f.own.posted], what).toEqual([]);
        }
    });
    it("A BROWSER THAT LISTS NO ANCESTORS: posted to the top with the dock's origin as the target, never to any origin", () => {
        for (const above of [undefined, []]) {
            const f = frame(above, 2);
            expect(saySent({}, f.from)).toBe(true);
            expect(f.top.posted.map((p) => p.target)).toEqual([HOME]);
            expect(f.parent.posted).toEqual([]);
        }
    });
    it("A DOCUMENT THAT IS ITS OWN TOP (a tab of its own): nothing is posted", () => {
        for (const above of [undefined, [HOME]]) {
            const own = { ...windowOf("the tab"), top: null as unknown, location: above ? { ancestorOrigins: above } : {}, origin: SUPERVISOR };
            own.top = own;
            expect(saySent({}, own as SentFrom)).toBe(false);
            expect(own.posted).toEqual([]);
        }
        // (And a document with no top at all; and where there is no window, as in this test's own environment.)
        expect(saySent({}, { top: null, location: {}, origin: SUPERVISOR })).toBe(false);
        expect(saySent({})).toBe(false);
    });
});

describe("what the word holds", () => {
    it("`background` is carried for a background send, and for no other", () => {
        const said = (who: { background?: unknown }) => {
            const f = frame([HOME]);
            saySent(who, f.from);
            return f.top.posted.map((p) => p.message);
        };
        expect(said({ background: true })).toEqual([{ type: SENT_WORD, background: true }]);
        for (const who of [{}, { background: undefined }, { background: false }, { background: "true" }, { background: 1 }]) {
            const [word] = said(who);
            expect(word).toEqual({ type: SENT_WORD });
            expect(Object.keys(word as object)).toEqual(["type"]);
        }
    });
    it("its type and `background`, and NOTHING ELSE of what the seam knows: no path, no app, no account, no words, no bytes", () => {
        const f = frame([TOKENS, HOME]);
        const who = { path: "plugin", app: "tokens", shell: "home", person: "alice", as: "bob", background: true, words: "pay bob", bytes: Uint8Array.of(1, 2, 3) };
        saySent(who, f.from);
        expect(f.top.posted).toHaveLength(1);
        expect(Object.keys(f.top.posted[0].message as object).sort()).toEqual(["background", "type"]);
        expect(f.top.posted[0].message).toStrictEqual({ type: SENT_WORD, background: true });
    });
});
