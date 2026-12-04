// @vitest-environment node
// The accounts an app has been entered as in this browser, as the frame
// answers its page (accounts-of.ts; the `accounts` request of
// common-lib's client-plugin.ts).
import { describe, expect, it } from "vitest";

import { CLIENT_HOST_ANSWERS, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { type AccountSources, accountsOf, heldAccounts } from "./accounts-of";
import type { SessionRead } from "./session-reader";

const session = (user: string | null, accounts: string[]): SessionRead => ({ ok: true, session: { user, accounts }, names: undefined });
/** Sources that note what they were asked. */
const sources = (held: unknown, read: SessionRead) => {
    const asked: string[] = [];
    const given: AccountSources = {
        held: async (app) => {
            asked.push(`held ${app}`);
            return held;
        },
        session: async (app) => {
            asked.push(`session ${app}`);
            return read;
        },
    };
    return { given, asked };
};

describe("the accounts an app has been entered as in this browser", () => {
    it("in a browser that shares storage: the accounts connected to the app, in the order connected", async () => {
        // The frame is not kept apart: the vault's frame is not the source (`held` says nothing).
        const s = sources(undefined, session("bob", ["alice", "bob"]));
        expect(await accountsOf("tokens2", s.given)).toEqual(["alice", "bob"]);
        expect(s.asked).toEqual(["held tokens2", "session tokens2"]);
        // Nobody is entered now: the accounts it was entered as are still its accounts.
        expect(await accountsOf("tokens2", sources(undefined, session(null, ["alice"])).given)).toEqual(["alice"]);
    });

    it("in a browser that keeps storage apart: the accounts the vault's frame holds grants of for the app, the one placed last first", async () => {
        // This frame's own record there is only what was taken up under this app's pages, and is not asked.
        const s = sources({ partition: true, accounts: ["bob", "alice"], at: 1700000000000 }, session("bob", ["bob"]));
        expect(await accountsOf("tokens2", s.given)).toEqual(["bob", "alice"]);
        expect(s.asked).toEqual(["held tokens2"]);
        // A frame of the vault that holds no grant for the app: no accounts, and still not the other record.
        expect(await accountsOf("tokens2", sources({ partition: true, accounts: [], at: 0 }, session("bob", ["bob"])).given)).toEqual([]);
    });

    it("the vault's frame sees the vault's own storage (it keeps no grants): this origin's record is the source", async () => {
        const s = sources({ partition: false, accounts: [], at: 0 }, session("alice", ["alice"]));
        expect(await accountsOf("tokens2", s.given)).toEqual(["alice"]);
    });

    it("neither source answers: no accounts", async () => {
        expect(await accountsOf("tokens2", sources(undefined, { ok: false, why: "the client key is in a cookie" }).given)).toEqual([]);
        expect(await accountsOf("tokens2", sources("nonsense", { ok: false, why: "no" }).given)).toEqual([]);
        const failing: AccountSources = {
            held: async () => {
                throw new Error("the vault did not answer");
            },
            session: async () => session("alice", ["alice"]),
        };
        expect(await accountsOf("tokens2", failing)).toEqual([]);
        // No app (the origin is not an app's): nothing is asked.
        const s = sources({ partition: true, accounts: ["alice"] }, session("alice", ["alice"]));
        expect(await accountsOf("", s.given)).toEqual([]);
        expect(s.asked).toEqual([]);
    });

    it("lists account names only, each once", async () => {
        expect(heldAccounts({ partition: true, accounts: ["alice", 7, "alice", "Not A Name", null, "bob", "<script>"] })).toEqual(["alice", "bob"]);
        expect(heldAccounts({ partition: true, accounts: "alice" })).toBeUndefined();
        expect(heldAccounts({ accounts: ["alice"] })).toBeUndefined();
        expect(heldAccounts(null)).toBeUndefined();
        const many = Array.from({ length: 200 }, (_, i) => `a${i}`);
        expect((await accountsOf("tokens2", sources(undefined, session(null, many)).given)).length).toBe(64);
    });

    it("is asked for by a request that names no app, and the frame says it answers it", () => {
        expect(CLIENT_HOST_ANSWERS).toContain("accounts");
        expect(isClientPluginRequest({ type: "CLIENT_PLUGIN_REQUEST", channel: "c", action: "accounts", id: 1 })).toBe(true);
        expect(isClientPluginRequest({ type: "CLIENT_PLUGIN_REQUEST", channel: "c", action: "accounts" })).toBe(false);
    });
});
