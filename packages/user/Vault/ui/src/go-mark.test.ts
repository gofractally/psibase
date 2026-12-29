// `go` in the vault's page's address is honoured only on the page's own note, and the use of the passkey is taken for
// that page's one thing only on the same note (go-mark.ts).
import { describe, expect, it } from "vitest";

import { noteGo, takeAsked, takeGo } from "./go-mark";

const storage = () => {
    const kept = new Map<string, string>();
    return { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) };
};
/** The vault's page's own address, as it notes it: for alice, with the request `t1`, to carry on with `show`. */
const BACK = "https://vault.net.example/?account=alice-name&export=t1&go=show";
/** The note the page leaves as the visitor presses for that, at the moment 1000. */
const noted = () => {
    const s = storage();
    noteGo(s, "show", "alice-name", "t1", BACK, 1000);
    return s;
};

describe("carrying on after the passkey", () => {
    it("only what this page was doing, for the same account and request, once, within ten minutes", () => {
        const s = noted();
        expect(takeGo(s, "show", "alice-name", "t1", 2000)).toBe(true);
        expect(takeGo(s, "show", "alice-name", "t1", 2000)).toBe(false);
        for (const [go, account, ticket, at] of [["destroy", "alice-name", "t1", 2000], ["show", "mallory1", "t1", 2000], ["show", "alice-name", "t2", 2000], ["show", "alice-name", "t1", 1000 + 600_001], ["show", "alice-name", "t1", 999]] as const) {
            expect(takeGo(noted(), go, account, ticket, at)).toBe(false);
        }
    });
    it("nothing without a note: an address alone carries nothing on", () => {
        expect(takeGo(storage(), "destroy", "alice-name", "t1")).toBe(false);
        const s = storage();
        s.setItem("psibase-vault.go.v1", "not json");
        expect(takeGo(s, "destroy", "alice-name", "t1")).toBe(false);
    });
});

describe("the use of the passkey is taken for the vault's page's one thing ONLY WHERE THAT PAGE ASKED, by its note", () => {
    it("ASKED: the note is there for this account and for the very address the visitor goes back to, within ten minutes", () => {
        expect(takeAsked(noted(), "alice-name", BACK, 2000)).toBe(true);
    });

    it("ASKED ONCE: the same address a second time is not asked", () => {
        const s = noted();
        takeAsked(s, "alice-name", BACK, 2000);
        expect(takeAsked(s, "alice-name", BACK, 2000)).toBe(false);
    });

    it.each<[string, string, string, number]>([
        ["the note is for another account", "mallory1", BACK, 2000],
        ["the address goes back to another action", "alice-name", BACK.replace("go=show", "go=destroy"), 2000],
        ["the address goes back with another request", "alice-name", BACK.replace("export=t1", "export=t2"), 2000],
        ["the note is older than ten minutes", "alice-name", BACK, 1000 + 600_001],
        ["the note is of a later moment than now", "alice-name", BACK, 999],
    ])("NOT ASKED: %s", (_what, account, back, now) => {
        expect(takeAsked(noted(), account, back, now)).toBe(false);
    });

    it("WHAT DID NOT MATCH IS ASKED NO MORE: the asking is taken out of the note either way", () => {
        const s = noted();
        takeAsked(s, "mallory1", BACK, 2000);
        expect(takeAsked(s, "alice-name", BACK, 2000)).toBe(false);
    });

    it("THE REST OF THE NOTE STAYS for the page that left it: it carries on once the visitor is back", () => {
        const s = noted();
        takeAsked(s, "alice-name", BACK, 2000);
        expect(takeGo(s, "show", "alice-name", "t1", 3000)).toBe(true);
    });

    it.each<[string, string | undefined]>([
        ["no note", undefined],
        ["what is kept there is no note", "not json"],
        ["a note whose moment is a text", JSON.stringify({ go: "show", account: "alice-name", ticket: "t1", at: "1000", back: BACK })],
    ])("NOT ASKED: %s", (_what, kept) => {
        const s = storage();
        if (kept !== undefined) s.setItem("psibase-vault.go.v1", kept);
        expect(takeAsked(s, "alice-name", BACK, 2000)).toBe(false);
    });

    it("WHERE THE TAB DOES NOT TAKE THE NOTE BACK, NOTHING WAS ASKED: an asking that could be read a second time is not one", () => {
        const s = noted();
        const refuses = {
            getItem: s.getItem,
            setItem: () => {
                throw new Error("refused");
            },
        };
        expect(takeAsked(refuses, "alice-name", BACK, 2000)).toBe(false);
    });
});
