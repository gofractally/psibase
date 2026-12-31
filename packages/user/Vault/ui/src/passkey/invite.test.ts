import { afterEach, describe, expect, it, vi } from "vitest";

import { inviteAddress, inviteOrigin, openChannel, readOutcome } from "./invite";

describe("what the sign-up page posts to the window that opened it (the invite service's page, another origin)", () => {
    const INVITE = "https://invite.psibase.io";
    /** What lies beside the bytes in a buffer they were cut out of. */
    const BESIDE = 0xee;
    /** Four bytes as an array that is a window onto a larger buffer: 16 other bytes before it and 8 after. */
    const cutOut = () => {
        const whole = new Uint8Array(28).fill(BESIDE);
        whole.set([1, 2, 3, 4], 16);
        return whole.subarray(16, 20);
    };
    /** Everything the opener's `postMessage` was handed, each time. */
    const opened = () => {
        const posted: unknown[][] = [];
        vi.stubGlobal("window", { addEventListener: () => undefined });
        const channel = openChannel(INVITE, { postMessage: (...handed: unknown[]) => void posted.push(handed) } as unknown as Window)!;
        return { posted, channel };
    };
    const whole = (array: Uint8Array) => Array.from(new Uint8Array(array.buffer));
    afterEach(() => vi.unstubAllGlobals());

    it("a question and a word go to the opener at the invite service's origin, and nothing comes with them", async () => {
        const { posted, channel } = opened();
        const asked = channel.ask("create", { name: "bob", owner: { key: "02ab", seq: "0" } }, 0);
        channel.tell("failed", { code: "name-taken" });
        expect(posted).toEqual([
            [{ name: "bob", owner: { key: "02ab", seq: "0" }, invite: 1, n: 1, ask: "create" }, INVITE],
            [{ code: "name-taken", invite: 1, n: 0, ask: "failed" }, INVITE],
        ]);
        expect(await asked).toBeUndefined();
    });

    it("AN ARRAY IN WHAT A CALLER HANDS, CUT OUT OF A LARGER BUFFER, LEAVES AS AN ARRAY OF EXACTLY ITS OWN SIZE, asked or told: nothing that lay beside it crosses", async () => {
        const { posted, channel } = opened();
        const asked = channel.ask("create", { name: "bob", owner: { key: cutOut() } }, 0);
        channel.tell("failed", { why: [cutOut()] });
        const [question, word] = posted.map(([message]) => message) as [{ owner: { key: Uint8Array } }, { why: Uint8Array[] }];
        expect([whole(question.owner.key), whole(word.why[0])]).toEqual([[1, 2, 3, 4], [1, 2, 3, 4]]);
        expect(await asked).toBeUndefined();
    });

    it("what cannot be looked into is not posted: the question is refused and the word throws", async () => {
        const { posted, channel } = opened();
        await expect(channel.ask("create", { owner: new ArrayBuffer(4) }, 0)).rejects.toThrow("the message.owner is an ArrayBuffer: bytes are posted as a Uint8Array of their own size, and nothing was posted");
        expect(() => channel.tell("failed", { why: new Map() })).toThrow("nothing was posted");
        expect(posted).toEqual([]);
    });
});

describe("a sign-up with an invite", () => {
    it("speaks to the invite service of this network and nobody else", () => {
        expect(inviteOrigin("psibase.io", "https:")).toBe("https://invite.psibase.io");
        expect(inviteAddress("https://invite.psibase.io/i/8f3k2a", "psibase.io", "https:")?.pathname).toBe("/i/8f3k2a");
        for (const other of [
            null,
            "",
            "https://invite.psibase.io/",
            "https://invite.psibase.io/i/8F3K2A",
            "https://invite.psibase.io/i/8f3k2a?x=1",
            "https://invite.psibase.io/i/8f3k2a#secret",
            "http://invite.psibase.io/i/8f3k2a",
            "https://invite.psibase.io.evil.example/i/8f3k2a",
            "https://evil.psibase.io/i/8f3k2a",
            "https://user@invite.psibase.io/i/8f3k2a",
        ])
            expect(inviteAddress(other, "psibase.io", "https:")).toBeUndefined();
    });

    it("reads an answer as data", () => {
        expect(readOutcome({ created: true })).toEqual({ created: true });
        expect(readOutcome({ created: false, code: "name-taken" })).toEqual({ created: false, code: "name-taken" });
        expect(readOutcome({ created: "yes" })).toEqual({ created: false, code: "refused" });
        expect(readOutcome({ code: "<b>anything</b>" })).toEqual({ created: false, code: "refused" });
        expect(readOutcome(undefined)).toEqual({ created: false, code: "refused" });
    });

    it("reads a list of checkers that could not be had as a code of its own, each of the two kinds: never as a refusal, whose sentence says to press again", () => {
        expect(readOutcome({ created: false, code: "network-cannot", detail: "this chain cannot check that type of key" })).toEqual({ created: false, code: "network-cannot" });
        expect(readOutcome({ created: false, code: "no-answer", detail: "the network did not say which code checks a key (503)" })).toEqual({ created: false, code: "no-answer" });
    });
});
