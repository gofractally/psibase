// A VISITOR on a network that lets nobody in unidentified (the identity
// gate), at trade's own public host (the standard's G6). The fault, as it
// was seen on the demo chain: token names as "#2 / #1", the line
// "signed-out: the network no longer takes this sign-in; sign in again"
// and "Not live". Its cause: the plugin asked the WALLET's plugin how the
// market's tokens are written; the wallet reads the token service's host,
// which is not public; the node answered "sign-in required" and the host
// ended the visitor's session.
import { describe, expect, it } from "vitest";

import { seeded } from "../mock/plugin";
import { withKept } from "./token-cache";

const visitor = (asBefore: boolean) => {
    const plugin = seeded(4);
    plugin.gate = true;
    plugin.asksWalletForVisitor = asBefore;
    return plugin;
};

describe("a visitor behind the identity gate", () => {
    it("THE FAULT, as it was: the wallet is asked for a visitor, and the session is over for every later call", async () => {
        const plugin = visitor(true);
        const entered = await plugin.call("enter", { market: 0 });
        expect(plugin.walletReads.visitor).toBeGreaterThan(0);
        expect(entered.tokens.every((t) => !t.known)).toBe(true);
        expect(plugin.state().status).toBe("stale");
        expect(plugin.state().reason).toContain("signed-out");
        await expect(plugin.call("candles", { market: 1, interval: 60, first: 100, after: "" })).rejects.toThrow("signed-out");
        await expect(plugin.call("enter", { market: 1 })).rejects.toThrow("signed-out");
    });

    it("mended: nothing that needs an account is asked; the public view is whole and stays", async () => {
        const plugin = visitor(false);
        const entered = await plugin.call("enter", { market: 0 });
        expect(plugin.walletReads).toEqual({ all: 0, visitor: 0 });
        expect(plugin.service.requests.personal).toBe(0);
        expect(plugin.state().status).toBe("live");
        expect(entered.market).toBe(1);
        expect(entered.bids.length).toBeGreaterThan(3);
        expect(entered.trades.length).toBeGreaterThan(0);
        // A token is shown by its number, said as not known: no name and no decimal places are made up.
        expect(entered.tokens).toEqual([
            { id: 1, precision: 0, label: "Token 1", known: false },
            { id: 2, precision: 0, label: "Token 2", known: false },
        ]);
        // The other public reads go on being answered.
        expect((await plugin.call("candles", { market: 1, interval: 60, first: 100, after: "" })).unavailable).toBe(false);
        expect((await plugin.call("token", { id: 2 })).known).toBe(false);
        expect(plugin.walletReads.all).toBe(0);
        // What is personal is refused by the plugin itself, without a request.
        await expect(plugin.call("mine", { market: 1 })).rejects.toThrow("sign in first");
        await expect(plugin.call("wallet", { token: 1 })).rejects.toThrow("sign in first");
        expect(plugin.service.requests.personal).toBe(0);
    });

    it("signed in, the wallet says how the tokens are written", async () => {
        const plugin = visitor(false);
        plugin.signIn("alice");
        const entered = await plugin.call("enter", { market: 0 });
        expect(entered.tokens.map((t) => [t.label, t.precision, t.known])).toEqual([
            ["PSI", 4, true],
            ["USD", 4, true],
        ]);
    });
});

describe("what this device learned of a token is kept for a visitor's view", () => {
    it("keeps what an account's view was told, and gives it where the plugin does not know", () => {
        const kept = new Map<string, string>();
        const storage = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
        const unknown = [{ id: 1, precision: 0, label: "Token 1", known: false }];
        expect(withKept(unknown, storage)).toEqual(unknown);
        withKept([{ id: 1, precision: 4, label: "PSI", known: true }], storage);
        expect(withKept(unknown, storage)).toEqual([{ id: 1, precision: 4, label: "PSI", known: true }]);
        expect(withKept([{ id: 9, precision: 0, label: "Token 9", known: false }], storage)[0].known).toBe(false);
    });
});
