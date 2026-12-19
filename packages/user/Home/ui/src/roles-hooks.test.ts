import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";

import { isNetworksOwn, mayFrame } from "./arrive";
import { MAX_OWNERS, NEW_ACCOUNT_PATH, OWNED_AUTH, SHARED_AUTH, connectRoles, makeAccountWays, roles, standingAsked } from "./roles-hooks";
import { COULD_NOT_ASK } from "./roles-core";
import { hooksLive } from "./hooks-live";

/** The registry's client plugin, answered by the test: the dock's live hooks ask it, as the dock does (hooks-live.ts `rolesOf`). */
const registry = (answer: () => Promise<unknown>) => {
    const live = hooksLive();
    // (Nothing of background transactions, or of who may read the record of what was sent, is asked here: the door's part for them answers nothing.)
    live.connect({ ask: () => answer(), on: () => undefined, listen: () => undefined, live: () => () => undefined, backgroundHeard: () => () => undefined, backgroundAnswer: () => Promise.resolve({ ok: true }), backgroundList: () => () => undefined, backgroundSet: () => Promise.resolve({ ok: true }), signedHeard: () => () => undefined, signedAnswer: () => Promise.resolve({ ok: true }), signedList: () => () => undefined, signedSet: () => Promise.resolve({ ok: true }), signedMissed: () => Promise.resolve({ ok: true, missed: [], more: false }), signedTold: () => Promise.resolve({ ok: true }) });
    return live.rolesOf;
};

/** The accounts service's answer through the dock's host, and what was asked of it. */
const node = (reply: () => Response) => {
    const asked: string[] = [];
    vi.stubGlobal("fetch", async (at: string) => (asked.push(at), reply()));
    return asked;
};
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
const noPlugin = () => Promise.reject(new Error("no supervisor yet"));

describe("which service is an account's own (roles-hooks authServiceOf): could not ask is not an answer", () => {
    afterEach(() => vi.unstubAllGlobals());
    it("BEFORE IT IS KNOWN WHO IS SIGNED IN nothing is sent, and the question FAILS: it does not answer 'none'", async () => {
        const asked = node(() => json({ data: { getAccount: { authService: "auth-sig" } } }));
        connectRoles(registry(noPlugin), () => undefined);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        // (Nor for a visitor.)
        connectRoles(registry(noPlugin), () => null);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        expect(asked).toEqual([]);
    });
    it("ONCE THE PERSON IS KNOWN it is asked through the dock's own host, and the answer is the service", async () => {
        const asked = node(() => json({ data: { getAccount: { authService: "auth-sig" } } }));
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.authServiceOf("alice")).toBe("auth-sig");
        expect(asked).toEqual(["/proxy/accounts/graphql"]);
    });
    it("ANSWERED, AND THERE IS NONE (no such account): undefined, an answer", async () => {
        node(() => json({ data: { getAccount: null } }));
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.authServiceOf("ghost")).toBeUndefined();
    });
    it("THE NODE REFUSED, or said nothing readable: the question fails; it is not 'none'", async () => {
        connectRoles(registry(noPlugin), () => "alice");
        node(() => json({ error: "busy" }, 503));
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        node(() => json({ errors: [{ message: "no" }] }));
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
    });
});

describe("the accounts an account may act as (roles-hooks rolesOf): only a list is an answer", () => {
    it("the registry's list is the answer, and an empty list is an answer of none", async () => {
        connectRoles(registry(async () => [{ account: "union", auth_service: "auth-multi", level: "approve" }]), () => "alice");
        expect((await roles.rolesOf("alice")).map((r) => r.account)).toEqual(["union"]);
        connectRoles(registry(async () => []), () => "alice");
        expect(await roles.rolesOf("alice")).toEqual([]);
    });
    it("what is no account's name has none, and the registry is not asked about it", async () => {
        let asked = 0;
        connectRoles(registry(async () => (asked++, [{ account: "union", auth_service: "auth-multi", level: "approve" }])), () => "alice");
        expect([await roles.rolesOf("Not An Account"), await roles.rolesOf(""), asked]).toEqual([[], [], 0]);
    });
    it("THE REGISTRY COULD NOT BE ASKED, or answered something that is no list: the question FAILS; it does not answer 'none'", async () => {
        connectRoles(registry(noPlugin), () => "alice");
        await expect(roles.rolesOf("alice")).rejects.toThrow();
        connectRoles(registry(async () => null), () => "alice");
        await expect(roles.rolesOf("alice")).rejects.toThrow(COULD_NOT_ASK);
    });
});

describe("where an account stands (roles-hooks standingAsked, standingOf): the producers speak for it, or they do not", () => {
    afterEach(() => vi.unstubAllGlobals());
    /** A chain: each account's auth service, and the owner of each account an owner speaks for. */
    const chain = (auth: Record<string, string>, owner: Record<string, string>) => {
        const asked: string[] = [];
        return {
            asked,
            authOf: async (account: string) => (asked.push(`auth ${account}`), auth[account]),
            ownerOf: async (account: string) => (asked.push(`owner ${account}`), owner[account] ? { owner: owner[account], auth: auth[owner[account]] } : undefined),
        };
    };
    const NETWORK = { accounts: "auth-delg", root: "auth-delg", "producers+3": "producers", alice: "auth-sig", shop: "auth-delg", mallory: "auth-sig", lookalike: "auth-delg", moved: "auth-sig" };
    // (`moved`: it has a key of its own now, and the row of the owner it once had is still there.)
    const OWNERS = { accounts: "root", root: "producers+3", shop: "alice", lookalike: "mallory", moved: "root" };
    it("an account owned by the network's root, which the producers own: the producers speak for it", async () => {
        const c = chain(NETWORK, OWNERS);
        expect(await standingAsked("accounts", c.authOf, c.ownerOf)).toEqual({ there: true, producers: true });
        expect(c.asked).toEqual(["auth accounts", "owner accounts", "owner root"]);
    });
    it("an account a PERSON owns, or one with a key of its own: there, and not the producers'", async () => {
        const c = chain(NETWORK, OWNERS);
        expect(await standingAsked("shop", c.authOf, c.ownerOf)).toEqual({ there: true, producers: false });
        expect(await standingAsked("lookalike", c.authOf, c.ownerOf)).toEqual({ there: true, producers: false });
        expect(await standingAsked("alice", c.authOf, c.ownerOf)).toEqual({ there: true, producers: false });
        expect(await standingAsked("moved", c.authOf, c.ownerOf)).toEqual({ there: true, producers: false });
    });
    it("NO SUCH ACCOUNT: not there, and nothing more is asked", async () => {
        const c = chain(NETWORK, OWNERS);
        expect(await standingAsked("ghost", c.authOf, c.ownerOf)).toEqual({ there: false, producers: false });
        expect(c.asked).toEqual(["auth ghost"]);
    });
    it("an owner that names no owner, and owners without end, are not the producers: the asking stops", async () => {
        const orphan = chain({ a: "auth-delg" }, {});
        expect(await standingAsked("a", orphan.authOf, orphan.ownerOf)).toEqual({ there: true, producers: false });
        const ring = chain({ a: "auth-delg", b: "auth-delg" }, { a: "b", b: "a" });
        expect(await standingAsked("a", ring.authOf, ring.ownerOf)).toEqual({ there: true, producers: false });
        expect(ring.asked.filter((q) => q.startsWith("owner")).length).toBe(MAX_OWNERS);
    });
    it("COULD NOT BE ASKED, at any step: the question fails; it is not 'not the producers'", async () => {
        const c = chain(NETWORK, OWNERS);
        await expect(standingAsked("accounts", c.authOf, async () => Promise.reject(new Error("no answer")))).rejects.toThrow();
        await expect(standingAsked("accounts", async () => Promise.reject(new Error("no answer")), c.ownerOf)).rejects.toThrow();
    });
    it("ASKED OF THE CHAIN through the dock's own host: the accounts service, then the owner of each account in turn", async () => {
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (at: string, init: { body: string }) => {
            asked.push(`${at} ${init.body}`);
            if (at === "/proxy/accounts/graphql") return json({ data: { getAccount: { authService: "auth-delg" } } });
            return init.body.includes('"accounts"') ? json({ data: { owner: { owner: "root" }, ownerAuth: "auth-delg" } }) : json({ data: { owner: { owner: "producers+3" }, ownerAuth: "producers" } });
        });
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.standingOf("accounts")).toEqual({ there: true, producers: true });
        expect(asked).toEqual([
            '/proxy/accounts/graphql { getAccount(accountName: "accounts") { authService } }',
            '/proxy/auth-delg/graphql { owner(account: "accounts") { owner } ownerAuth(account: "accounts") }',
            '/proxy/auth-delg/graphql { owner(account: "root") { owner } ownerAuth(account: "root") }',
        ]);
    });
    it("an owner's name that is not an account's is put into no question: not the producers", async () => {
        vi.stubGlobal("fetch", async (at: string) => (at === "/proxy/accounts/graphql" ? json({ data: { getAccount: { authService: "auth-delg" } } }) : json({ data: { owner: { owner: 'x") { owner } }' }, ownerAuth: "auth-delg" } })));
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.standingOf("accounts")).toEqual({ there: true, producers: false });
    });
});

describe("the rows that make an account (roles-hooks makeAccountWays)", () => {
    it("are two, each the auth service's own page that makes one: an owned account, then a shared one", () => {
        expect(makeAccountWays()).toEqual([
            { way: "make", id: "me-make-owned", label: "＋ New account", app: OWNED_AUTH, path: NEW_ACCOUNT_PATH },
            { way: "make", id: "me-make-shared", label: "＋ New shared account", app: SHARED_AUTH, path: NEW_ACCOUNT_PATH },
        ]);
        expect([OWNED_AUTH, SHARED_AUTH, NEW_ACCOUNT_PATH]).toEqual(["auth-delg", "auth-multi", "/new.html"]);
    });

    it("open a page the dock frames ONLY BY ITS OWN RULE: the store does not list the service and the producers speak for its account", async () => {
        // Each service's account is owned by the network's root, which is the producers' own; another service of
        // the same kind somebody else made is owned by them.
        const auth: Record<string, string> = { "auth-delg": "auth-delg", "auth-multi": "auth-delg", root: "producers", "auth-fake": "auth-delg", mallory: "auth-sig" };
        const owner: Record<string, string> = { "auth-delg": "root", "auth-multi": "root", "auth-fake": "mallory" };
        const standing = (app: string) =>
            standingAsked(
                app,
                async (account) => auth[account],
                async (account) => (owner[account] ? { owner: owner[account], auth: auth[owner[account]] } : undefined),
            );
        const framed = async (app: string, listed: boolean) => mayFrame({ app, inDock: false, networksOwn: isNetworksOwn({ listed, standing: await standing(app) }) });
        for (const row of makeAccountWays()) {
            expect(await framed(row.app, false)).toBe(true);
            // (Listed in the store, it is the person's to add: not framed for one who has not.)
            expect(await framed(row.app, true)).toBe(false);
        }
        expect(await framed("auth-fake", false)).toBe(false);
        // (Not asked yet, or it could not be asked: never framed.)
        expect(mayFrame({ app: OWNED_AUTH, inDock: false, networksOwn: isNetworksOwn({ listed: false, standing: undefined }) })).toBe(false);
    });

    it("are drawn a finger high, and pressed open the row's own page in the dock", () => {
        const css = readFileSync(new URL("./dock.css", import.meta.url), "utf8");
        expect(css).toMatch(/\.item\.make \{ min-height: 44px; \}/);
        const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
        expect(main).toContain('class: "item make", type: "button", id: row.id, "data-do": "make-account", "data-make": row.id }, row.label)');
        expect(main).toContain("return show(make.app, make.path, true, undefined, \"pressed\");");
        expect(main).toContain("accountWays(isListed(INVITE_APP), makeAccountWays())");
    });
});
