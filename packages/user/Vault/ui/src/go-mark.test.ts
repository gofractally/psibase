// `go` in the vault's page's address is honoured only on the page's own note (go-mark.ts).
import { describe, expect, it } from "vitest";

import { noteGo, takeGo } from "./go-mark";

const storage = () => {
    const kept = new Map<string, string>();
    return { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) };
};

describe("carrying on after the passkey", () => {
    it("only what this page was doing, for the same account and request, once, within ten minutes", () => {
        const s = storage();
        noteGo(s, "show", "alice-name", "t1", 1000);
        expect(takeGo(s, "show", "alice-name", "t1", 2000)).toBe(true);
        expect(takeGo(s, "show", "alice-name", "t1", 2000)).toBe(false);
        for (const [go, account, ticket, at] of [["destroy", "alice-name", "t1", 2000], ["show", "mallory1", "t1", 2000], ["show", "alice-name", "t2", 2000], ["show", "alice-name", "t1", 1000 + 600_001], ["show", "alice-name", "t1", 999]] as const) {
            noteGo(s, "show", "alice-name", "t1", 1000);
            expect(takeGo(s, go, account, ticket, at)).toBe(false);
        }
    });
    it("nothing without a note: an address alone carries nothing on", () => {
        expect(takeGo(storage(), "destroy", "alice-name", "t1")).toBe(false);
        const s = storage();
        s.setItem("psibase-vault.go.v1", "not json");
        expect(takeGo(s, "destroy", "alice-name", "t1")).toBe(false);
    });
});
