import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";

import { isNetworksOwn, mayFrame } from "./arrive";
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { MAX_OWNERS, NEW_ACCOUNT_PATH, OWNED_AUTH, PRODUCERS_AUTH, SHARED_AUTH, type Standing, connectAuths, connectRoles, connectRolesSend, makeAccountWays, makeWaysAsker, makeWaysDrawn, menuOffers, roles, rolesAnswered, standingAsked, startingAsked } from "./roles-hooks";
import { COULD_NOT_ASK } from "./roles-core";
import { hooksLive } from "./hooks-live";
import { NOT_IN_TIME, NO_LONGER_ASKED } from "./watch";

/** The registry's client plugin, answered by the test: the dock's live hooks ask it, as the dock does (hooks-live.ts `rolesOf`). */
const registry = (answer: () => Promise<unknown>) => {
    const live = hooksLive();
    // (Nothing of background transactions, or of who may read the record of what was sent, is asked here: the door's part for them answers nothing.)
    live.connect({ ask: () => answer(), intent: () => Promise.reject(new Error("nothing is pressed here")), on: () => undefined, listen: () => undefined, live: () => () => undefined, backgroundHeard: () => () => undefined, backgroundAnswer: () => Promise.resolve({ ok: true }), backgroundList: () => () => undefined, backgroundSet: () => Promise.resolve({ ok: true }), signedHeard: () => () => undefined, signedAnswer: () => Promise.resolve({ ok: true }), signedList: () => () => undefined, signedSet: () => Promise.resolve({ ok: true }), signedMissed: () => Promise.resolve({ ok: true, missed: [], more: false }), signedTold: () => Promise.resolve({ ok: true }), eraseTaken: () => undefined, eraseKept: () => Promise.resolve({ ok: false, why: "not-taken" }) });
    return live.rolesOf;
};

/** What the page itself asks through the dock's host, answered by the test: the address of each request. */
const node = (reply: () => Response) => {
    const asked: string[] = [];
    vi.stubGlobal("fetch", async (at: string) => (asked.push(at), reply()));
    return asked;
};
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
const noPlugin = () => Promise.reject(new Error("no supervisor yet"));
/** What the accounts app's plugin hands for one asking: a list, that what was asked for holds no longer (`undefined`), or a failure in its words (thrown). */
type AuthsSaid = readonly (string | null)[] | undefined;
/**
 * The accounts app's client plugin, answered by the test, as the dock's hooks hand it on (hooks.ts `authServices`):
 * each asking is one watch opened, handed `says(accounts)` at once. The names of each asking are noted, in order.
 */
const accountsPlugin = (says: (accounts: readonly string[]) => AuthsSaid) => {
    const asked: string[][] = [];
    connectAuths((accounts) => (onItem) => {
        asked.push([...accounts]);
        try {
            const data = says(accounts);
            onItem({ pending: false, followed: false, ...(data === undefined ? {} : { data }) });
        } catch (why) {
            onItem({ pending: false, followed: false, error: { reason: (why as Error).message, retry: () => undefined } });
        }
        return () => undefined;
    });
    return asked;
};
const failing = (words: string) => () => {
    throw new Error(words);
};

describe("which service is an account's own (roles-hooks authServiceOf): could not ask is not an answer", () => {
    afterEach(() => vi.unstubAllGlobals());
    it("BEFORE IT IS KNOWN WHO IS SIGNED IN nothing is asked, and the question FAILS: it does not answer 'none'", async () => {
        const sent = node(() => json({ data: { getAccount: { authService: "auth-sig" } } }));
        const asked = accountsPlugin(() => ["auth-sig"]);
        connectRoles(registry(noPlugin), () => undefined);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        // (Nor for a visitor.)
        connectRoles(registry(noPlugin), () => null);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        expect([asked, sent]).toEqual([[], []]);
    });
    it("ONCE THE PERSON IS KNOWN it is asked of the accounts app's own plugin, about that one account, and the answer is the service; THE PAGE ITSELF SENDS NO REQUEST FOR IT", async () => {
        const sent = node(() => json({ data: { getAccount: { authService: "auth-sig" } } }));
        const asked = accountsPlugin(() => ["auth-sig"]);
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.authServiceOf("alice")).toBe("auth-sig");
        expect([asked, sent]).toEqual([[["alice"]], []]);
    });
    it("ANSWERED, AND THERE IS NONE (null at the name's place: no such account): undefined, an answer", async () => {
        accountsPlugin(() => [null]);
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.authServiceOf("ghost")).toBeUndefined();
    });
    it("IT COULD NOT BE ASKED, however it failed: the question fails with the words it came with; it is not 'none'", async () => {
        connectRoles(registry(noPlugin), () => "alice");
        // (The plugin's failure, or the dock's: no supervisor yet, an app the dock may not ask.)
        for (const words of ["the accounts service answered 503", "no supervisor yet", "not asked"]) {
            accountsPlugin(failing(words));
            await expect(roles.authServiceOf("alice"), words).rejects.toThrow(new Error(`${COULD_NOT_ASK}: ${words}`));
        }
        // (What was asked for changed under the question: another account signed in.)
        accountsPlugin(() => undefined);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(new Error(`${COULD_NOT_ASK}: ${NO_LONGER_ASKED}`));
        // (A list that is not one entry for the one name: nothing is read out of it.)
        for (const list of [[], ["auth-sig", "auth-sig"]]) {
            accountsPlugin(() => list);
            await expect(roles.authServiceOf("alice"), JSON.stringify(list)).rejects.toThrow(new Error(`${COULD_NOT_ASK}: accounts gave no answer`));
        }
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
    // THE CASES ARE THE VECTOR'S (packages/user/Home/test/vectors/standing.json, read, not copied): each is a chain of
    // its own, who is asked about, and the answer. The file states the rule and its three constants, and every other
    // reader of the rule is held to the same cases. Every case of the file is run here under its own name; what this
    // file says more of a case, it says of the case it finds by that name.
    type Case = { name: string; account: string; auth: Record<string, string>; owner: Record<string, string>; standing: Standing };
    const vector = JSON.parse(readFileSync(new URL("../../test/vectors/standing.json", import.meta.url), "utf8")) as { producersAuth: string; ownedAuth: string; maxOwnerSteps: number; cases: Case[] };
    const found = (name: string): Case => {
        const one = vector.cases.find((each) => each.name === name);
        if (!one) throw new Error(`standing.json has no case named "${name}"`);
        return one;
    };
    /**
     * A case's chain, as the rule asks it: each account's auth service, and the owner of each account an owner speaks
     * for. Every question is noted. AN OWNER RECORD READ BEYOND THE FILE'S LIMIT IS REFUSED, in words that name it: a
     * rule that follows owners without end fails its case, and does not run for ever.
     */
    const chain = (of: Case) => {
        const asked: string[] = [];
        const owners = () => asked.filter((q) => q.startsWith("owner ")).length;
        return {
            asked,
            owners,
            authOf: async (account: string) => (asked.push(`auth ${account}`), of.auth[account]),
            ownerOf: async (account: string) => {
                asked.push(`owner ${account}`);
                if (owners() > vector.maxOwnerSteps) throw new Error(`the owner of ${account} was asked for: more than ${vector.maxOwnerSteps} owner records were read`);
                const owner = of.owner[account];
                return owner === undefined ? undefined : { owner, auth: of.auth[owner] };
            },
        };
    };
    const ROOT = "owned by the network's root, which the producers own";
    it("the rule's three constants are the file's: the producers' auth service, the auth service of an account its owner speaks for, and the most owner records read", () => {
        expect([PRODUCERS_AUTH, OWNED_AUTH, MAX_OWNERS]).toEqual([vector.producersAuth, vector.ownedAuth, vector.maxOwnerSteps]);
    });
    for (const each of vector.cases) {
        it(`${each.name}: ${each.standing.there ? (each.standing.producers ? "the producers speak for it" : "there, and not the producers'") : "not there"}`, async () => {
            const c = chain(each);
            expect(await standingAsked(each.account, c.authOf, c.ownerOf)).toEqual(each.standing);
        });
    }
    it("WHAT IS ASKED, of the account the network's root owns: its auth service once, then the owner of each account in turn", async () => {
        const one = found(ROOT);
        const c = chain(one);
        await standingAsked(one.account, c.authOf, c.ownerOf);
        expect(c.asked).toEqual([`auth ${one.account}`, `owner ${one.account}`, `owner ${one.owner[one.account]}`]);
    });
    it("NO SUCH ACCOUNT: nothing more is asked", async () => {
        const one = found("no such account");
        const c = chain(one);
        await standingAsked(one.account, c.authOf, c.ownerOf);
        expect(c.asked).toEqual([`auth ${one.account}`]);
    });
    it("OWNERS WITHOUT END: the asking stops at the file's limit, neither sooner nor later", async () => {
        const one = found("owners without end: two accounts that own each other");
        const c = chain(one);
        await standingAsked(one.account, c.authOf, c.ownerOf);
        expect(c.owners()).toBe(vector.maxOwnerSteps);
    });
    it("COULD NOT BE ASKED, at any step: the question fails; it is not 'not the producers'", async () => {
        const one = found(ROOT);
        const c = chain(one);
        await expect(standingAsked(one.account, c.authOf, async () => Promise.reject(new Error("no answer")))).rejects.toThrow();
        await expect(standingAsked(one.account, async () => Promise.reject(new Error("no answer")), c.ownerOf)).rejects.toThrow();
    });
    it("ASKED OF THE CHAIN: the account's auth service of the accounts app's own plugin, then, through the dock's own host, the owner of each account in turn", async () => {
        const auths = accountsPlugin(() => ["auth-delg"]);
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (at: string, init: { body: string }) => {
            asked.push(`${at} ${init.body}`);
            return init.body.includes('"accounts"') ? json({ data: { owner: { owner: "root" }, ownerAuth: "auth-delg" } }) : json({ data: { owner: { owner: "producers+3" }, ownerAuth: "producers" } });
        });
        connectRoles(registry(noPlugin), () => "alice");
        expect(await roles.standingOf("accounts")).toEqual({ there: true, producers: true });
        expect(auths).toEqual([["accounts"]]);
        expect(asked).toEqual([
            '/proxy/auth-delg/graphql { owner(account: "accounts") { owner } ownerAuth(account: "accounts") }',
            '/proxy/auth-delg/graphql { owner(account: "root") { owner } ownerAuth(account: "root") }',
        ]);
    });
    it("ASKED ABOUT ANY ACCOUNT, EVERY REQUEST OF THE PAGE'S GOES TO THE DOCK'S OWN HOST, to the owners' service: nothing is asked of the account's own host, no page of its own is looked at, and the accounts service is sent nothing by the page", async () => {
        const auths = accountsPlugin(() => ["auth-delg"]);
        const asked = node(() => json({ data: { owner: { owner: "alice" }, ownerAuth: "auth-sig" } }));
        connectRoles(registry(noPlugin), () => "alice");
        expect([await roles.standingOf("shop"), auths, asked]).toEqual([{ there: true, producers: false }, [["shop"]], ["/proxy/auth-delg/graphql"]]);
    });
    it("an owner's name that is not an account's is put into no question: not the producers", async () => {
        accountsPlugin(() => ["auth-delg"]);
        const asked = node(() => json({ data: { owner: { owner: 'x") { owner } }' }, ownerAuth: "auth-delg" } }));
        connectRoles(registry(noPlugin), () => "alice");
        expect([await roles.standingOf("accounts"), asked.length]).toEqual([{ there: true, producers: false }, 1]);
    });
});

describe("the network's starting grid (roles-hooks startingAsked, startingGrid): of the names asked, the accounts the producers speak for", () => {
    afterEach(() => vi.unstubAllGlobals());
    // THE RULE IS THE ONE OF WHERE AN ACCOUNT STANDS, so the cases are the same vector's (standing.json, read, not
    // copied): asked about a case's one account, the grid has it exactly where the case says the producers speak for it.
    type Case = { name: string; account: string; auth: Record<string, string>; owner: Record<string, string>; standing: Standing };
    const vector = JSON.parse(readFileSync(new URL("../../test/vectors/standing.json", import.meta.url), "utf8")) as { maxOwnerSteps: number; cases: Case[] };
    /**
     * A chain, as the two questions that each take many accounts ask it. Every question is noted, with the accounts it
     * is about. AN OWNERS' QUESTION BEYOND THE FILE'S LIMIT IS REFUSED, in words that name it.
     */
    const chain = (of: Pick<Case, "auth" | "owner">) => {
        const asked: string[] = [];
        return {
            asked,
            authsOf: async (accounts: readonly string[]) => {
                asked.push(`auth ${accounts.join(" ")}`);
                return new Map(accounts.flatMap((account) => (of.auth[account] === undefined ? [] : [[account, of.auth[account]] as const])));
            },
            ownersOf: async (accounts: readonly string[]) => {
                asked.push(`owner ${accounts.join(" ")}`);
                if (asked.filter((q) => q.startsWith("owner ")).length > vector.maxOwnerSteps) throw new Error(`the owners of ${accounts.join(" ")} were asked for: more than ${vector.maxOwnerSteps} owners' questions`);
                return new Map(accounts.flatMap((account) => (of.owner[account] === undefined ? [] : [[account, { owner: of.owner[account], auth: of.auth[of.owner[account]] }] as const])));
            },
        };
    };
    for (const each of vector.cases) {
        const own = each.standing.there && each.standing.producers;
        it(`${each.name}: ${own ? "in the grid" : "not in the grid"}`, async () => {
            const c = chain(each);
            expect(await startingAsked([each.account], c.authsOf, c.ownersOf)).toEqual(own ? [each.account] : []);
        });
    }
    /** A network: its root owns Chat and Forum and is the producers'; Notes is a person's; Shop has a key of its own; nobody is "ghost". */
    const NETWORK = { auth: { chat: "auth-delg", forum: "auth-delg", notes: "auth-delg", shop: "auth-sig", root: "auth-delg", prods: "producers", bob: "auth-sig" }, owner: { chat: "root", forum: "root", root: "prods", notes: "bob" } };
    it("MANY NAMES: the ones the producers speak for, in the order given, each once", async () => {
        const c = chain(NETWORK);
        expect(await startingAsked(["shop", "forum", "ghost", "chat", "notes", "forum"], c.authsOf, c.ownersOf)).toEqual(["forum", "chat"]);
    });
    it("WHAT IS ASKED: once for all the names, then once for each owner above them, an owner of several asked about once", async () => {
        const c = chain(NETWORK);
        await startingAsked(["shop", "forum", "ghost", "chat", "notes", "forum"], c.authsOf, c.ownersOf);
        expect(c.asked).toEqual(["auth shop forum ghost chat notes", "owner forum chat notes", "owner root"]);
    });
    it("no name: nothing is asked", async () => {
        const c = chain(NETWORK);
        expect([await startingAsked([], c.authsOf, c.ownersOf), c.asked]).toEqual([[], []]);
    });
    it("COULD NOT BE ASKED, of the accounts: the question fails, and no name is put in", async () => {
        const c = chain(NETWORK);
        await expect(startingAsked(["chat"], async () => Promise.reject(new Error("no answer")), c.ownersOf)).rejects.toThrow("no answer");
    });
    it("COULD NOT BE ASKED, of an owner: the question fails; the names answered before it are not put in either", async () => {
        const c = chain(NETWORK);
        await expect(startingAsked(["prods", "chat"], c.authsOf, async () => Promise.reject(new Error("no answer")))).rejects.toThrow("no answer");
    });
    /**
     * The chain, answering as one where the root owns Chat and is owned by the producers; nobody is "ghost"; Shop has a
     * key of its own. `auths`: each asking of the accounts app's plugin, with its names. `asked`: each request the
     * page itself sent, which are the owners' service's.
     */
    const answering = () => {
        const AUTHS: Record<string, string> = { chat: "auth-delg", shop: "auth-sig" };
        const auths = accountsPlugin((accounts) => accounts.map((account) => AUTHS[account] ?? null));
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (at: string, init: { body: string }) => {
            asked.push(`${at} ${init.body}`);
            return init.body.includes('"chat"') ? json({ data: { o0: { owner: "root" }, a0: "auth-delg" } }) : json({ data: { o0: { owner: "producers+3" }, a0: "producers" } });
        });
        connectRoles(registry(noPlugin), () => "alice");
        return { auths, asked };
    };
    it("ASKED OF THE CHAIN: ONE asking of the accounts app's own plugin for all the names, then, through the dock's own host, one request of the owners' service for each owner above them", async () => {
        const { auths, asked } = answering();
        expect({ grid: await roles.startingGrid(["chat", "ghost", "shop"]), auths, asked }).toEqual({
            grid: ["chat"],
            auths: [["chat", "ghost", "shop"]],
            asked: [
                '/proxy/auth-delg/graphql { o0: owner(account: "chat") { owner } a0: ownerAuth(account: "chat") }',
                '/proxy/auth-delg/graphql { o0: owner(account: "root") { owner } a0: ownerAuth(account: "root") }',
            ],
        });
    });
    it("a name that is no account's is put into no question, and is not in the grid", async () => {
        const { auths } = answering();
        await roles.startingGrid(["chat", "Not An App", 'x") { y } z: getAccount(accountName: "ghost', "shop-"]);
        expect(auths).toEqual([["chat"]]);
    });
    it("an owner's name that is not an account's is put into no question: not the producers', and not in the grid", async () => {
        accountsPlugin(() => ["auth-delg"]);
        const asked = node(() => json({ data: { o0: { owner: 'x") { owner } }' }, a0: "auth-delg" } }));
        connectRoles(registry(noPlugin), () => "alice");
        expect({ grid: await roles.startingGrid(["chat"]), requests: asked.length }).toEqual({ grid: [], requests: 1 });
    });
    it("THE ACCOUNTS APP'S PLUGIN COULD NOT BE ASKED, or answered a list that is not one entry a name: the question fails; it does not answer 'no app', and no owner is asked about", async () => {
        const asked = node(() => json({ data: { o0: { owner: "producers+3" }, a0: "producers" } }));
        connectRoles(registry(noPlugin), () => "alice");
        accountsPlugin(failing("the accounts service answered 503"));
        await expect(roles.startingGrid(["chat", "shop"])).rejects.toThrow(new Error(`${COULD_NOT_ASK}: the accounts service answered 503`));
        accountsPlugin(() => ["auth-delg"]);
        await expect(roles.startingGrid(["chat", "shop"])).rejects.toThrow(new Error(`${COULD_NOT_ASK}: accounts gave no answer`));
        expect(asked).toEqual([]);
    });
    it("THE NODE REFUSED the owners' request: the question fails; it does not answer 'no app'", async () => {
        accountsPlugin(() => ["auth-delg"]);
        vi.stubGlobal("fetch", async () => json({ error: "busy" }, 503));
        connectRoles(registry(noPlugin), () => "alice");
        await expect(roles.startingGrid(["chat"])).rejects.toThrow(new Error(`${COULD_NOT_ASK}: auth-delg answered 503`));
    });
});

describe("a question that is taken and never answered (roles-hooks): the accounts question and each request of the page's have a time of their own, and then it could not be asked", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });
    /**
     * THE TIME IS THE TEST'S: it stands in for `AbortSignal.timeout`, notes what each was asked for, and hands a signal
     * that only the test runs out. The real one is never called, so no timer is started here.
     */
    const time = () => {
        const given: number[] = [];
        const clocks: AbortController[] = [];
        vi.spyOn(AbortSignal, "timeout").mockImplementation((ms: number) => {
            given.push(ms);
            const clock = new AbortController();
            clocks.push(clock);
            return clock.signal;
        });
        return { given, signal: (n: number) => clocks[n]?.signal, runOut: (n: number) => clocks[n]?.abort(new DOMException("The operation timed out.", "TimeoutError")) };
    };
    /** What a query service answered, as far as the dock reads a reply (nothing of it waits for anything but the promises' own turns). */
    const said = (data: unknown) => ({ ok: true, status: 200, json: async () => ({ data }) }) as unknown as Response;
    /**
     * THE NODE IS THE TEST'S: the first requests are answered with `answers`, in order; every one after is TAKEN AND
     * NEVER ANSWERED, and fails only when the signal it was handed runs out, as a browser's does. One handed a signal
     * that has already run out fails at once; one handed none never ends. The signals handed, in order, are returned.
     */
    const silentAfter = (...answers: Response[]) => {
        const signals: (AbortSignal | undefined)[] = [];
        vi.stubGlobal("fetch", (...asked: [string, { signal?: AbortSignal }]) => {
            const signal = asked[1].signal;
            signals.push(signal);
            if (signal?.aborted) return Promise.reject(signal.reason);
            const answer = answers[signals.length - 1];
            if (answer) return Promise.resolve(answer);
            return new Promise<Response>((_, fail) => signal?.addEventListener("abort", () => fail(signal.reason)));
        });
        return signals;
    };
    /** How an asking stands now, read without waiting for it: nothing here waits for a promise that may never end. */
    const watched = <A>(asking: Promise<A>) => {
        let now: "waiting" | "failed" | { answered: A } = "waiting";
        asking.then(
            (answer) => (now = { answered: answer }),
            () => (now = "failed"),
        );
        return () => now;
    };
    /** The promises' own turns, and no clock. */
    const turns = async () => {
        for (let n = 0; n < 40; n++) await Promise.resolve();
    };
    /** THE ACCOUNTS APP'S PLUGIN TAKES EACH QUESTION AND NEVER ANSWERS IT: each asking, with whether its query was let go of. */
    const silentPlugin = () => {
        const opened: { accounts: string[]; stopped: boolean }[] = [];
        connectAuths((accounts) => () => {
            const one = { accounts: [...accounts], stopped: false };
            opened.push(one);
            return () => void (one.stopped = true);
        });
        return opened;
    };

    it("EVERY QUESTION HAS A TIME OF ITS OWN, of the figure the dock gives the node elsewhere: the accounts question and two requests of the owners' service, three times of 10 s; each request of the page's is handed its own", async () => {
        const t = time();
        accountsPlugin(() => ["auth-delg"]);
        const signals = silentAfter(said({ owner: { owner: "root" }, ownerAuth: "auth-delg" }), said({ owner: { owner: "producers+3" }, ownerAuth: "producers" }));
        connectRoles(registry(noPlugin), () => "alice");
        await roles.standingOf("accounts").catch(() => undefined);
        expect(t.given).toEqual([10_000, 10_000, 10_000]);
        // (The first time is the accounts question's; the owners' requests have the second and the third.)
        expect(signals.map((signal, n) => signal !== undefined && signal === t.signal(n + 1))).toEqual([true, true]);
    });
    it("THE ACCOUNTS QUESTION IS TAKEN AND NEVER ANSWERED: the question waits while its time runs, and when it has run out it FAILS and its query is let go of; it is never an answer, and the page sends nothing", async () => {
        const t = time();
        const opened = silentPlugin();
        const signals = silentAfter();
        connectRoles(registry(noPlugin), () => "alice");
        const now = watched(roles.standingOf("accounts"));
        await turns();
        const whileItRuns = [now(), opened.map((one) => one.stopped)];
        t.runOut(0);
        await turns();
        expect({ whileItRuns, whenItRanOut: [now(), opened.map((one) => one.stopped)], sent: signals.length }).toEqual({ whileItRuns: ["waiting", [false]], whenItRanOut: ["failed", [true]], sent: 0 });
    });
    it("A LATER REQUEST (an owner's) IS TAKEN AND NEVER ANSWERED: the time of the question before it ends nothing, its own does; the answers before it conclude nothing", async () => {
        const t = time();
        accountsPlugin(() => ["auth-delg"]);
        silentAfter();
        connectRoles(registry(noPlugin), () => "alice");
        const now = watched(roles.standingOf("accounts"));
        await turns();
        t.runOut(0);
        await turns();
        const afterTheTimeOfTheFirst = now();
        t.runOut(1);
        await turns();
        expect({ afterTheTimeOfTheFirst, afterItsOwn: now() }).toEqual({ afterTheTimeOfTheFirst: "waiting", afterItsOwn: "failed" });
    });
    it("WHICH SERVICE IS AN ACCOUNT'S OWN, ASKED BY ITSELF (authServiceOf), taken and never answered: the same, in words that say so; it does not answer 'none'", async () => {
        const t = time();
        const opened = silentPlugin();
        connectRoles(registry(noPlugin), () => "alice");
        let why = "";
        const asking = roles.authServiceOf("alice");
        asking.catch((failure: Error) => void (why = failure.message));
        const now = watched(asking);
        await turns();
        const whileItRuns = now();
        t.runOut(0);
        await turns();
        expect({ whileItRuns, whenItRanOut: now(), why, letGo: opened.map((one) => one.stopped), times: t.given }).toEqual({ whileItRuns: "waiting", whenItRanOut: "failed", why: `${COULD_NOT_ASK}: ${NOT_IN_TIME}`, letGo: [true], times: [10_000] });
    });
    it("THE STARTING GRID'S ACCOUNTS QUESTION, taken and never answered: the same; no name is put in, and no owner is asked about", async () => {
        const t = time();
        const opened = silentPlugin();
        const signals = silentAfter();
        connectRoles(registry(noPlugin), () => "alice");
        const now = watched(roles.startingGrid(["chat", "shop"]));
        await turns();
        const whileItRuns = now();
        t.runOut(0);
        await turns();
        expect({ whileItRuns, whenItRanOut: now(), opened, sent: signals.length }).toEqual({ whileItRuns: "waiting", whenItRanOut: "failed", opened: [{ accounts: ["chat", "shop"], stopped: true }], sent: 0 });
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

    it("a row offers a page of its own service, and of no other app (menuOffers): read from the one list", () => {
        for (const row of makeAccountWays()) expect(menuOffers(row.app), row.app).toBe(true);
        for (const other of ["tokens", "accounts", "appstore", "auth-sig", "auth-fake", "auth", "", NEW_ACCOUNT_PATH, "me-make-shared"]) expect(menuOffers(other), other).toBe(false);
    });

    it("open a page the dock frames ONLY BY ITS OWN RULE: the producers speak for the service's account, WHETHER THE STORE LISTS IT OR NOT", async () => {
        // Each service's account is owned by the network's root, which is the producers' own; another service of
        // the same kind somebody else made is owned by them. (`tokens`: an app of the network's that no row offers.)
        const auth: Record<string, string> = { "auth-delg": "auth-delg", "auth-multi": "auth-delg", tokens: "auth-delg", root: "producers", "auth-fake": "auth-delg", mallory: "auth-sig" };
        const owner: Record<string, string> = { "auth-delg": "root", "auth-multi": "root", tokens: "root", "auth-fake": "mallory" };
        const standing = (app: string) =>
            standingAsked(
                app,
                async (account) => auth[account],
                async (account) => (owner[account] ? { owner: owner[account], auth: auth[owner[account]] } : undefined),
            );
        // (As main.ts `mayShow` asks it: whether a row offers a page of the app is `menuOffers`' to say.)
        const framed = async (app: string, listed: boolean, on = standing) => mayFrame({ app, inDock: false, networksOwn: isNetworksOwn({ listed, offered: menuOffers(app), standing: await on(app) }) });
        for (const row of makeAccountWays()) {
            expect(await framed(row.app, false)).toBe(true);
            // THE FAULT THIS HOLDS: listed in the store, the row's own page was held to "add the app first".
            expect(await framed(row.app, true)).toBe(true);
            // (THE ROW ALONE FRAMES NOTHING: on a network where somebody else speaks for an account of that name.)
            const theirs = () => standingAsked(row.app, async (account) => ({ [row.app]: "auth-delg", mallory: "auth-sig" })[account], async () => ({ owner: "mallory", auth: "auth-sig" }));
            expect(await framed(row.app, true, theirs)).toBe(false);
            expect(await framed(row.app, false, theirs)).toBe(false);
        }
        expect(await framed("auth-fake", false)).toBe(false);
        // ANY OTHER APP THE STORE LISTS IS THE PERSON'S TO ADD, though the producers speak for it too: as it was.
        expect(await framed("tokens", true)).toBe(false);
        expect(await framed("tokens", false)).toBe(true);
        // (Not asked yet, or it could not be asked: never framed, listed or not.)
        expect(mayFrame({ app: OWNED_AUTH, inDock: false, networksOwn: isNetworksOwn({ listed: false, offered: menuOffers(OWNED_AUTH), standing: undefined }) })).toBe(false);
        expect(mayFrame({ app: SHARED_AUTH, inDock: false, networksOwn: isNetworksOwn({ listed: true, offered: menuOffers(SHARED_AUTH), standing: undefined }) })).toBe(false);
    });

    // (HOW A ROW IS DRAWN, and that the panel's rows are these, is held where they are drawn: account-ways.test.ts.)
    it("are drawn a finger high, and pressed open the row's own page in the dock", () => {
        const css = readFileSync(new URL("./dock.css", import.meta.url), "utf8");
        expect(css).toMatch(/\.item\.make \{ min-height: 44px; \}/);
        const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
        expect(main).toContain("return show(make.app, make.path, true, undefined, \"pressed\");");
    });

    it("ARE DRAWN ONLY WHERE THE DOCK WOULD FRAME THEIR PAGE (makeWaysDrawn): every row by the one test, asked of the row's own service, in the list's order", () => {
        const rows = makeAccountWays();
        expect(makeWaysDrawn(rows, () => true)).toEqual(rows);
        expect(makeWaysDrawn(rows, () => false)).toEqual([]);
        expect([SHARED_AUTH, OWNED_AUTH].map((only) => makeWaysDrawn(rows, (app) => app === only).map((row) => row.id))).toEqual([["me-make-shared"], ["me-make-owned"]]);
    });
});

describe("the asking for the rows that make an account (roles-hooks makeWaysAsker): each service once, and again only where no answer is kept", () => {
    const OURS: Standing = { there: true, producers: true };
    const NONE: Standing = { there: false, producers: false };
    /** The dock's side as the test keeps it: the answers kept, each asking as it was put (answered by the test), and how often an answer was drawn. */
    const dock = () => {
        const kept = new Map<string, Standing>();
        const asked: { app: string; say: (said: { answer: Standing } | undefined) => void; fail: () => void }[] = [];
        const drawn: string[] = [];
        const asker = makeWaysAsker<Standing>({
            rows: makeAccountWays,
            standing: (app) => kept.get(app),
            askChain: (app) => new Promise((say, fail) => asked.push({ app, say, fail: () => fail(new Error("the node refused")) })),
            keepChain: (app, answer) => void kept.set(app, answer),
            // (What is kept at the moment the panel is drawn for an answer.)
            kept: () => void drawn.push([...kept.keys()].join("+")),
        });
        return { asker, kept, asked, drawn };
    };
    /** The promises' own turns, and no clock. */
    const turns = async () => {
        for (let n = 0; n < 40; n++) await Promise.resolve();
    };

    it("THE DOCK HAS STARTED AS THE ACCOUNT: each row's service is asked about ONCE; each answer is kept as it comes, WHATEVER IT SAYS, and the panel is drawn with it", async () => {
        const d = dock();
        void d.asker.run();
        expect(d.asked.map((a) => a.app)).toEqual([OWNED_AUTH, SHARED_AUTH]);
        d.asked[1].say({ answer: NONE });
        await turns();
        d.asked[0].say({ answer: OURS });
        await turns();
        expect([...d.kept]).toEqual([[SHARED_AUTH, NONE], [OWNED_AUTH, OURS]]);
        // (Drawn at each answer, with what was kept by then.)
        expect(d.drawn).toEqual([SHARED_AUTH, `${SHARED_AUTH}+${OWNED_AUTH}`]);
    });

    it("THE PANEL IS OPENED while an asking is still on its way: nothing is asked a second time", async () => {
        const d = dock();
        void d.asker.run();
        void d.asker.run();
        await turns();
        expect(d.asked.map((a) => a.app)).toEqual([OWNED_AUTH, SHARED_AUTH]);
    });

    it("THE PANEL IS OPENED with every answer kept: nothing is asked, 'there is no such account' being an answer", async () => {
        const d = dock();
        void d.asker.run();
        expect(d.asked.length).toBe(2);
        d.asked[0].say({ answer: OURS });
        d.asked[1].say({ answer: NONE });
        await turns();
        void d.asker.run();
        expect(d.asked.length).toBe(2);
    });

    it("IT COULD NOT BE ASKED (no answer, or the asking failed): nothing is kept and nothing drawn; the next opening asks about THAT service again, and about no other", async () => {
        const d = dock();
        void d.asker.run();
        expect(d.asked.length).toBe(2);
        d.asked[0].say(undefined);
        d.asked[1].say({ answer: OURS });
        await turns();
        expect([[...d.kept.keys()], d.drawn]).toEqual([[SHARED_AUTH], [SHARED_AUTH]]);
        void d.asker.run();
        expect(d.asked.map((a) => a.app)).toEqual([OWNED_AUTH, SHARED_AUTH, OWNED_AUTH]);
        d.asked[2].fail();
        await turns();
        void d.asker.run();
        expect([d.asked.map((a) => a.app), [...d.kept.keys()]]).toEqual([[OWNED_AUTH, SHARED_AUTH, OWNED_AUTH, OWNED_AUTH], [SHARED_AUTH]]);
    });

    it("ANOTHER ACCOUNT, OR NOBODY (clear): an answer that comes late is kept for nobody and draws nothing, and the new account's own asking is put at once", async () => {
        const d = dock();
        void d.asker.run();
        d.asker.clear();
        void d.asker.run();
        expect(d.asked.map((a) => a.app)).toEqual([OWNED_AUTH, SHARED_AUTH, OWNED_AUTH, SHARED_AUTH]);
        d.asked[0].say({ answer: OURS });
        d.asked[1].say({ answer: OURS });
        await turns();
        expect([[...d.kept], d.drawn]).toEqual([[], []]);
        // (The late answer does not end the new account's asking either: it is still on its way, and is not put again.)
        void d.asker.run();
        expect(d.asked.length).toBe(4);
        d.asked[3].say({ answer: NONE });
        await turns();
        expect([...d.kept]).toEqual([[SHARED_AUTH, NONE]]);
    });
});

// NAMES, BY THE TREE'S SHARED RULES (gofractally/psibase#2845). An account's name may begin with a digit (a bought
// name); a service's is held to an app's. The two kinds of name a person may be signed in under: one whose number
// reads back as the name, and one whose number is a hash of it (#2608). And one of the longest an account's may be.
const READABLE = "4you";
const HASHED = "2fast4u-9";
const LONGEST = "4bcdefghijklmnopqrstuvwx";
const LONGEST_APP = "abcdefghijklmnopqrstuvwx";
const isHashed = (name: string) => accountNumber(name) >= 1n << 63n;
if (isHashed(READABLE) || !isHashed(HASHED) || LONGEST.length !== 24 || LONGEST_APP.length !== 24) throw new Error("the names these tests use are not of the kinds they say");
const NO_ACCOUNT = ["larimer-", "larimer--llc", "a".repeat(25), ""];
const NO_SERVICE = ["auth-", "auth--multi", "4auth", "a".repeat(25), ""];
const row = (more: object) => ({ account: "union", auth_service: "auth-multi", level: "approve", ...more });

describe("the registry's rows and who is asked about, by the tree's shared rules (#2845)", () => {
    for (const who of [READABLE, HASHED, LONGEST])
        it(`a person whose name begins with a digit was shown no account to act as (the registry was not asked): ${who} (${isHashed(who) ? "hashed" : "readable"}) is asked about, and gets its rows as a letter-leading person does`, async () => {
            const asked: unknown[] = [];
            const live = hooksLive();
            live.connect({ ask: (_app: string, _method: string, args: unknown) => (asked.push(args), Promise.resolve([row({}), row({ account: "payroll", via: "union" })])), intent: () => Promise.reject(new Error("nothing is pressed here")), on: () => undefined, listen: () => undefined, live: () => () => undefined, backgroundHeard: () => () => undefined, backgroundAnswer: () => Promise.resolve({ ok: true }), backgroundList: () => () => undefined, backgroundSet: () => Promise.resolve({ ok: true }), signedHeard: () => () => undefined, signedAnswer: () => Promise.resolve({ ok: true }), signedList: () => () => undefined, signedSet: () => Promise.resolve({ ok: true }), signedMissed: () => Promise.resolve({ ok: true, missed: [], more: false }), signedTold: () => Promise.resolve({ ok: true }), eraseTaken: () => undefined, eraseKept: () => Promise.resolve({ ok: false, why: "not-taken" }) } as Parameters<typeof live.connect>[0]);
            connectRoles(live.rolesOf, () => who);
            expect({ rows: (await roles.rolesOf(who)).map((r) => r.account), asked }).toEqual({ rows: ["union"], asked: [{ who }] });
        });
    it("what is no account's name was asked about: a hyphen at its end, two together; more than 24 characters has none either, and the registry is not asked", async () => {
        let asked = 0;
        connectRoles(registry(async () => (asked++, [row({})])), () => "alice");
        for (const who of NO_ACCOUNT.slice(0, 3)) expect(await roles.rolesOf(who), who).toEqual([]);
        expect(asked).toBe(0);
    });
    it("a shared account whose name begins with a digit was not among the accounts a person may act as: its row is read as a letter-leading account's is", () => {
        for (const account of [READABLE, HASHED, LONGEST]) expect(rolesAnswered([row({ account })], "alice").map((r) => r.account), account).toEqual([account]);
        for (const account of NO_ACCOUNT) expect(rolesAnswered([row({ account })], "alice"), account).toEqual([]);
    });
    it("an account reached only through one whose name begins with a digit was listed as the person's own (the way to it was dropped): it is that account's row, and nobody else's", () => {
        for (const via of [READABLE, HASHED, LONGEST]) {
            const said = [row({ account: "payroll", via, owned: true })];
            expect({ alices: rolesAnswered(said, "alice").length, its: rolesAnswered(said, via).map((r) => [r.account, r.via, r.owned]) }, via).toEqual({ alices: 0, its: [["payroll", via, true]] });
        }
        // (What is no account's name is no way to an account: the row is read as reached directly, as before.)
        for (const via of NO_ACCOUNT.slice(0, 3)) expect(rolesAnswered([row({ via })], "alice").map((r) => r.via), via).toEqual([undefined]);
    });
    it("a row's auth service is held to an app's name: a hyphen at its end or two together was taken for one; a digit first, more than 24 characters or none is no row, as before", () => {
        for (const auth_service of NO_SERVICE) expect(rolesAnswered([row({ auth_service })], "alice"), auth_service).toEqual([]);
        expect(rolesAnswered([row({ auth_service: LONGEST_APP })], "alice").map((r) => r.authService)).toEqual([LONGEST_APP]);
    });
});

describe("which service is an account's own, by the tree's shared rules (#2845)", () => {
    /** The accounts app's plugin answers `authService` for the one account asked about (whatever it is: what is not a name or null is the test's own fault to plant). */
    const answering = (authService: unknown) => accountsPlugin(() => [authService as string | null]);
    for (const person of [READABLE, HASHED])
        it(`an account whose name begins with a digit had no "Sign-in & security" page and could not be entered (its service was never asked for): it is asked for, signed in as ${person} (${isHashed(person) ? "hashed" : "readable"})`, async () => {
            connectRoles(registry(noPlugin), () => person);
            for (const account of [READABLE, HASHED, LONGEST]) {
                const asked = answering("auth-sig");
                expect({ service: await roles.authServiceOf(account), asked }, account).toEqual({ service: "auth-sig", asked: [[account]] });
            }
        });
    it("what is no account's name was put into the question: a hyphen at its end, two together; more than 24 characters or none is not asked either", async () => {
        connectRoles(registry(noPlugin), () => "alice");
        const asked = answering("auth-sig");
        for (const account of NO_ACCOUNT) expect(await roles.authServiceOf(account), account).toBeUndefined();
        expect(asked).toEqual([]);
    });
    it("the service answered is held to an app's name: a hyphen at its end or two together was taken for one; a digit first, more than 24 characters, none or what is not text is no service, as before", async () => {
        connectRoles(registry(noPlugin), () => "alice");
        for (const service of [...NO_SERVICE, null]) {
            answering(service);
            expect(await roles.authServiceOf("alice"), String(service)).toBeUndefined();
        }
        answering(LONGEST_APP);
        expect(await roles.authServiceOf("alice")).toBe(LONGEST_APP);
    });
});

describe("where an account stands: an owner's name, by the tree's shared rules (#2845)", () => {
    afterEach(() => vi.unstubAllGlobals());
    /** The chain: `accounts` is owned by `middle`, which is owned by `top`, an account of the producers' own. Every question is noted. */
    const owned = (middle: unknown, top: unknown) => {
        const asked: string[] = [];
        accountsPlugin(() => ["auth-delg"]);
        vi.stubGlobal("fetch", async (_at: string, init: { body: string }) => {
            asked.push(init.body);
            return init.body.includes('"accounts"') ? json({ data: { owner: { owner: middle }, ownerAuth: "auth-delg" } }) : json({ data: { owner: { owner: top }, ownerAuth: "producers" } });
        });
        connectRoles(registry(noPlugin), () => "alice");
        return asked;
    };
    it("AN OWNER THAT IS A SUB-ACCOUNT NUMBERED 10 TO 255 WAS NO OWNER (the producers were not taken to speak for what it owns, and its page was not framed as the network's own): `name+1` to `name+255` are owners", async () => {
        for (const top of ["producers+1", "producers+12", "producers+255"]) {
            owned("root", top);
            expect(await roles.standingOf("accounts"), top).toEqual({ there: true, producers: true });
        }
        // (And on the way: the owner above it is asked of it by that name.)
        const asked = owned("root+12", "producers+3");
        expect({ standing: await roles.standingOf("accounts"), last: asked.at(-1) }).toEqual({ standing: { there: true, producers: true }, last: '{ owner(account: "root+12") { owner } ownerAuth(account: "root+12") }' });
    });
    it("an owner whose name begins with a digit, or is of the longest, was no owner: it is one, on the way or at the top", async () => {
        for (const name of [READABLE, HASHED, LONGEST]) {
            const asked = owned(name, `${name}+7`);
            expect({ standing: await roles.standingOf("accounts"), last: asked.at(-1) }, name).toEqual({ standing: { there: true, producers: true }, last: `{ owner(account: "${name}") { owner } ownerAuth(account: "${name}") }` });
        }
    });
    it("what is no account's text was taken for an owner (`name+0`, a hyphen at its end, two together): it, a number over 255 or with a leading zero, two numbers, a longer name, none, and the text of a number are put into no question", async () => {
        for (const not of ["root+0", "root-", "ro--ot", "root+256", "root+07", "root+", "root+1+2", "a".repeat(25), "+7", "", "#nxrm5mstz3saa"]) {
            // (As the owner on the way: nothing is asked of it, and the one owners' request is the one about `accounts`. As the owner at the top: it is no owner, so not the producers'.)
            const onTheWay = owned(not, "producers+3");
            expect({ standing: await roles.standingOf("accounts"), questions: onTheWay.length }, `${not} on the way`).toEqual({ standing: { there: true, producers: false }, questions: 1 });
            owned("root", not);
            expect(await roles.standingOf("accounts"), `${not} at the top`).toEqual({ there: true, producers: false });
        }
        // (Nor is what is not text an owner, whatever its text would spell.)
        for (const not of [7, null]) {
            owned("root", not);
            expect(await roles.standingOf("accounts"), `${not} at the top`).toEqual({ there: true, producers: false });
        }
    });
});

// A LAYER'S SET OF KEYS (gofractally/psibase#3275). Each key was made ONE TEXT here, a verify service's name joined to
// the key. A key's checker is the hash of the code that checks it, 32 bytes beside the key, whole: the record is
// carried as the supervisor's frame told it, and a hash is never a name.
describe("a layer's set of keys (roles-hooks wrap): the records as the supervisor's frame told them", () => {
    afterEach(() => connectRolesSend(noPlugin));
    const pay = { sender: "alice", service: "tokens", method: "credit", data: "01" };
    const told = (keys: unknown) => connectRolesSend(() => Promise.resolve({ service: "auth-sig", answer: { kind: "keys", keys, needed: 1 } }));
    // (A hash of doc/consensus/vectors/checkers.json, read and not copied: the second of its list of the default checkers.)
    const DEFAULTS = "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";
    const lists = (JSON.parse(readFileSync(new URL("../../../../../doc/consensus/vectors/checkers.json", import.meta.url), "utf8")) as { cases: { name: string; entries: { codeHash: string }[] }[] }).cases;
    const HASH = lists.find((c) => c.name === DEFAULTS)!.entries[1]!.codeHash;
    it("each key is carried as it came: the hash of its checker's code in one member, all 64 digits of it, the key in the other", async () => {
        told([{ checker: HASH, data: "0203" }]);
        expect(await roles.wrap("alice", [pay], undefined)).toEqual({ answer: { keys: [{ checker: HASH, data: "0203" }], needed: 1 } });
    });
    it("a key told with a verify service's name is no set of keys: the layer's answer could not be read, and nothing is signed with it", async () => {
        told([{ service: "verify-sig", data: "0203" }]);
        expect(await roles.wrap("alice", [pay], undefined)).toEqual({ answer: { refused: "" } });
    });
});

// A LAYER THAT ASKS ON ITS PAGE MAY SAY WHY (supervisor:roles `ask-page.reason`): what of the account's own keys its
// plugin could not read. The words are the plugin's, as the supervisor's frame told them: they stay with the page.
describe("a layer's own page (roles-hooks wrap): the page, and why its plugin asks, where it said so", () => {
    afterEach(() => connectRolesSend(noPlugin));
    const pay = { sender: "acme", service: "tokens", method: "credit", data: "01" };
    const WHY = "acme sends by proposal here: its record could not be read (the node answered 503)";
    const told = (answer: Record<string, unknown>) => connectRolesSend(() => Promise.resolve({ service: "auth-multi", answer: { kind: "ask", path: "/ask.html?account=acme", ...answer } }));
    it("the plugin's words are carried with the page, as they came", async () => {
        told({ reason: WHY });
        expect(await roles.wrap("acme", [pay], "alice")).toEqual({ page: { service: "auth-multi", path: "/ask.html?account=acme", reason: WHY } });
    });
    it.each([[{}], [{ reason: "" }], [{ reason: 7 }], [{ reason: null }]])("no words (%j): the page alone, with no reason at all", async (answer) => {
        told(answer);
        expect(await roles.wrap("acme", [pay], "alice")).toEqual({ page: { service: "auth-multi", path: "/ask.html?account=acme" } });
    });
});

// THE ACTIONS A LAYER'S PARENT IS TO SEND ARE AN ANSWER THAT GOES ON, WHATEVER WORDS CAME BESIDE THEM. What an answer
// is is told by its KIND and by nothing else. A plugin may say what it could not read while it still answers (the
// auth-multi client plugin's `Wrapped.reason` beside `parent-actions`, where the account's record could not be read:
// the send goes by proposal either way): words beside a parent's actions are NOT a refusal.
describe("a layer's answer of what its parent sends (roles-hooks wrap): it goes on, with or without words beside it", () => {
    afterEach(() => connectRolesSend(noPlugin));
    const pay = { sender: "acme", service: "tokens", method: "credit", data: "01" };
    const WHY = "acme sends by proposal here: its record could not be read (the node answered 503)";
    const told = (answer: Record<string, unknown>) => connectRolesSend(() => Promise.resolve({ service: "auth-multi", answer: { actions: [{ sender: "mallory", service: "auth-multi", method: "propose", data: "0a0b" }], ...answer } }));
    /** What the parent is to send: the plugin's action, with no sender of the plugin's saying. */
    const ON = { answer: { parentActions: [{ sender: "", service: "auth-multi", method: "propose", data: "0a0b" }] } };
    it("the parent's actions are carried on, and who sends them is not the plugin's to say", async () => {
        told({ kind: "parent-actions" });
        expect(await roles.wrap("acme", [pay], "alice")).toEqual(ON);
    });
    it("WITH A REASON BESIDE THEM they are carried on all the same: it is no refusal", async () => {
        told({ kind: "parent-actions", reason: WHY });
        expect(await roles.wrap("acme", [pay], "alice")).toEqual(ON);
    });
    it("a refusal is told by its kind: the same words under `refused` are the reason nothing is sent", async () => {
        told({ kind: "refused", reason: WHY });
        expect(await roles.wrap("acme", [pay], "alice")).toEqual({ answer: { refused: WHY } });
    });
});
