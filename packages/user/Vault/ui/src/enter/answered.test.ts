// The note that the visitor answered the vault page's question before being
// sent to their passkey (enter/answered.ts).
import { describe, expect, it } from "vitest";

import { noteAnswered, takeAnswered } from "./answered";

const storage = () => {
    const kept = new Map<string, string>();
    return { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) };
};

describe("the note that the question is behind the visitor", () => {
    it("is nothing where the page left nothing: an address that says it came back from the passkey is only an address", () => {
        expect(takeAnswered(storage(), "tokens2", "alice")).toBe(false);
    });

    it("stands once, for the same app and account, for ten minutes", () => {
        const s = storage();
        noteAnswered(s, "tokens2", "alice", 1000);
        expect(takeAnswered(s, "tokens2", "alice", 2000)).toBe(true);
        expect(takeAnswered(s, "tokens2", "alice", 2000)).toBe(false);
        for (const [app, account, at] of [["evil", "alice", 2000], ["tokens2", "bob", 2000], ["tokens2", "alice", 1000 + 10 * 60 * 1000 + 1], ["tokens2", "alice", 999]] as const) {
            noteAnswered(s, "tokens2", "alice", 1000);
            expect(takeAnswered(s, app, account, at)).toBe(false);
            // (Gone once looked at.)
            expect(takeAnswered(s, "tokens2", "alice", 2000)).toBe(false);
        }
    });

    it("is nothing where what is kept is not a note", () => {
        const s = storage();
        s.setItem("psibase-vault.grant-answered.v1", "not json");
        expect(takeAnswered(s, "tokens2", "alice")).toBe(false);
    });
});
