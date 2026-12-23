// The same grant, given again with no question (again.ts; gofractally/psibase#3208): the rule the vault's own page
// decides by, and the sign-in page's note that its own record has the app entered as the account.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Asked, givenAgain, noteEntered, takeEntered } from "./again";
import { toB64Url } from "./transport";

/** Everything as it is where a grant is given again: the copy whole, the record at the epoch that stands, the note there. */
const all: Asked = { withoutPasskey: true, given: { epoch: 4 }, epoch: 4, entered: true };

describe("whether the vault's own page gives an app's pages their keys again with no question", () => {
    it("it does where its own copy needed no passkey, its record says the app was given the account at the epoch that stands, and the sign-in page said its record has the app entered as the account", () => {
        expect(givenAgain(all)).toBe(true);
        expect(givenAgain({ ...all, given: { epoch: 1 }, epoch: 1 })).toBe(true);
    });
    it("NOT where the passkey was needed in this visit: the account's vault, its unlock or its signing key was not here", () => {
        expect(givenAgain({ ...all, withoutPasskey: false })).toBe(false);
    });
    it("NOT where the sign-in page sent no note for this app and this account in this visit", () => {
        expect(givenAgain({ ...all, entered: false })).toBe(false);
    });
    it("NOT where the vault has no record that the app was given the account", () => {
        expect(givenAgain({ ...all, given: undefined })).toBe(false);
        expect(givenAgain({ ...all, given: undefined, epoch: undefined })).toBe(false);
    });
    it("NOT where the record says no epoch (it was written before the epoch was kept in it): that is `not given`, and the question is asked as it was", () => {
        expect(givenAgain({ ...all, given: {} })).toBe(false);
        expect(givenAgain({ ...all, given: { epoch: undefined } })).toBe(false);
    });
    it("NOT where the record's epoch is not the one that stands: the account was signed out of this browser since (behind), or the record is ahead of what can be read", () => {
        expect(givenAgain({ ...all, given: { epoch: 3 } })).toBe(false);
        expect(givenAgain({ ...all, given: { epoch: 5 } })).toBe(false);
    });
    it("NOT where the account's epoch cannot be read here, whatever the record says", () => {
        expect(givenAgain({ ...all, epoch: undefined })).toBe(false);
        expect(givenAgain({ ...all, given: { epoch: undefined }, epoch: undefined })).toBe(false);
    });
    it("NOT where what the record says for its epoch is not a number, though it reads the same", () => {
        expect(givenAgain({ ...all, given: { epoch: "4" } })).toBe(false);
        expect(givenAgain({ ...all, given: { epoch: null } })).toBe(false);
    });
});

describe("the sign-in page's note that its record has an app entered as an account", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });
    const NOW = 1_800_000_000_000;
    /** The node, for this host: what was put under each slot, taken once. */
    const node = () => {
        const kept = new Map<string, string>();
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            asked.push(`${init.method} ${url}`);
            const slot = /^\/common\/transit\/([a-z]+)(\/take)?$/.exec(url);
            if (!slot) return new Response("", { status: 404 });
            if (init.method === "PUT") return kept.set(slot[1], String(init.body)), new Response(null, { status: 204 });
            const value = kept.get(slot[1]);
            kept.delete(slot[1]);
            return value === undefined ? new Response("", { status: 404 }) : new Response(value, { status: 200 });
        });
        return { kept, asked };
    };
    const at = (ms: number) => vi.spyOn(Date, "now").mockReturnValue(ms);

    it("is left under its own slot, not the one a press is noted under, and says the app, the account and when", async () => {
        const { kept, asked } = node();
        at(NOW);
        await noteEntered("tokens", "alice4");
        expect(asked).toEqual(["PUT /common/transit/entered"]);
        expect([...kept.keys()]).toEqual(["entered"]);
        const said = JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(kept.get("entered")!.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0))));
        expect(said).toEqual({ v: 1, app: "tokens", account: "alice4", at: NOW });
    });
    it("stands for that app and that account, for two minutes, and is gone once taken", async () => {
        const { asked } = node();
        at(NOW);
        await noteEntered("tokens", "alice4");
        at(NOW + 120_000);
        expect(await takeEntered("tokens", "alice4")).toBe(true);
        expect(await takeEntered("tokens", "alice4")).toBe(false);
        expect(asked).toEqual(["PUT /common/transit/entered", "POST /common/transit/entered/take", "POST /common/transit/entered/take"]);
    });
    it("does not stand for another app, for another account, or once it is older than two minutes; and is gone all the same", async () => {
        const { kept } = node();
        for (const [app, account, later] of [
            ["wallet", "alice4", 0],
            ["tokens", "bob5", 0],
            ["tokens", "alice4", 120_001],
        ] as const) {
            at(NOW);
            await noteEntered("tokens", "alice4");
            at(NOW + later);
            expect(await takeEntered(app, account), `${app} ${account} ${later}`).toBe(false);
            expect(kept.size, `${app} ${account} ${later}`).toBe(0);
        }
    });
    it("a note of a press is not this note: what is under the slot of the chosen account says nothing here", async () => {
        const { kept } = node();
        at(NOW);
        kept.set("chosen", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app: "tokens", account: "alice4", at: NOW }))));
        expect(await takeEntered("tokens", "alice4")).toBe(false);
        expect([...kept.keys()]).toEqual(["chosen"]);
    });
    it("is not left for what is no app's name or no account's name: nothing is asked of the node", async () => {
        const { asked } = node();
        await expect(noteEntered("4you", "alice4")).rejects.toThrow("not an app and an account");
        await expect(noteEntered("tokens", "alice-")).rejects.toThrow("not an app and an account");
        await expect(noteEntered("", "alice4")).rejects.toThrow("not an app and an account");
        expect(asked).toEqual([]);
    });
    it("is not left where the node did not keep it: the one who asked is told", async () => {
        vi.stubGlobal("fetch", async () => new Response("no", { status: 403 }));
        await expect(noteEntered("tokens", "alice4")).rejects.toThrow(/403/);
    });
});
