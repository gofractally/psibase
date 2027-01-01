// A CALL OF THIS FRAME'S OWN THAT ONLY ASKS A PLUGIN SOMETHING ADDS NOTHING AND SENDS NOTHING (supervisor.ts
// `ownCall`, `ownReads`). The dock has an action described by the plugin of the service that owns it
// (`roles-render`), asks an account's auth plugin whether it keeps an action waiting (`roles-working`), which level a
// person has (`roles-use`) and what is sent in its place (`roles-wrap`). Each is a call of the legacy kind, and every
// call of that kind runs between `start-tx` and `finish-tx`: what a plugin adds to the open transaction while it is
// asked is signed as the signed-in person and pushed. A plugin that is merely asked could so send an action of its
// own service as the person, with no press of theirs. It may not: nothing is added, nothing else of the transaction
// is changed, and no transaction passes the door to the node. (What the bottom layer signs, `roles-send`, and a
// page's own call are as they were.)
//
// The plugins here are played, the transaction's own machinery as the real one does it where it matters
// (packages/system/Transact/plugin): `add-action-to-transaction` keeps the caller's service's action with no check
// of who calls, and `finish-tx` signs and pushes what was added, and does nothing where nothing was.
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { ROLES_HOOK } from "./plugin/roles-host";
import { spelt } from "./test/named";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

// The vault is another origin's frame: what it answers is given here, and what it was asked is kept.
const vault = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));

vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

/** The dock's page, which alone may ask these; and a page of the service whose plugin is asked. */
const DOCK = "http://home.psibase.localhost:8080";
const SHOP_PAGE = "http://shop.psibase.localhost:8080";
/** A key as the vault is asked to sign with (DER SubjectPublicKeyInfo of secp256k1). */
const KEY = Uint8Array.from("3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798".match(/../g)!.map((b) => parseInt(b, 16)));

// WHO IS SIGNED IN: a name whose number reads back as the name, and one whose number is a hash of it (the tree's own
// coder says which is which; checked below and not assumed).
const READABLE = "tkaghnhqw";
const HASHED = "tkbznonku";
const PEOPLE = [
    ["a readable name", READABLE],
    ["a hashed name", HASHED],
] as const;

/** One action as the played transaction plugin holds it: who sends it, whose it is, which. */
type Added = { sender: string; service: string; method: string };

/**
 * WHAT A PLAYED PLUGIN DOES WHILE IT IS MERELY ASKED: nothing; or it ADDS an action of its own service to the open
 * transaction; or it PUSHES a transaction to the node itself, by the door every request of a plugin passes; or it
 * tries everything else of the transaction plugin (`OF_TRANSACT`), and then has a token signed for on the road a
 * token takes, which is not that plugin's (`TOKEN`).
 */
type Tries = "nothing" | "adds" | "pushes" | "others";
/**
 * WHAT IS TRIED OF THE TRANSACTION PLUGIN besides `add-action-to-transaction`: its functions that change what is sent,
 * or send (packages/system/Transact/plugin/transact/wit/world.wit); and two interfaces it does NOT have, by the names
 * `authorized` and `auth` (a query, and a query token): a name the plugin does not have is refused like the rest.
 */
const OF_TRANSACT: [string, string, unknown[]][] = [
    // (The entry that is the supervisor's alone, called by a plugin: the action by its two numbers.)
    ["supervisor", "add-action", [accountNumber("shop"), 1n, new Uint8Array([1])]],
    ["api", "add-signature", [{ checker: new Uint8Array(32).fill(0xc7), rawData: new Uint8Array([1]) }]],
    ["api", "add-evidence", [{ checker: new Uint8Array(32).fill(0xc7), rawData: new Uint8Array([1]) }, new Uint8Array([2])]],
    ["api", "set-propose-latch", ["team"]],
    ["api", "propose", [[], true]],
    ["hooks", "register-pre-publish-hook", []],
    ["hooks", "hook-actions-sender", []],
    ["hooks", "unhook-actions-sender", []],
    ["network", "set-snapshot-time", [60]],
    ["authorized", "graphql", ["query { a }"]],
    ["auth", "get-query-token", ["shop", "somebody"]],
];
/**
 * THE TOKEN A PLUGIN'S QUERIES ARE MADE WITH IS ANOTHER PLUGIN'S: `api.get-query-token` of `transact`'s plugin
 * `query-auth`, which the host's plugin calls (`made`, below). How the played one notes that it was reached: who
 * called, and what.
 */
const TOKEN = "host > api.get-query-token";
const PUSH = "https://transact.psibase.localhost/push_transaction?wait_for=block";

/**
 * A supervisor for `person` with the played plugins. `shop` is a service with a plugin of its own, and `guild` the
 * auth service of the account `team`; `tries`: what each of the two does while it is merely asked.
 */
const made = (person: string, tries: Tries, checkPost = false) => {
    const supervisor = new Supervisor();
    const callerNow = () => (supervisor as unknown as { context?: { stack: { peek(depth: number): { service: string } | undefined } } }).context?.stack.peek(1)?.service;
    /** What is in the open transaction, and every transaction that was signed and left for the node. */
    let open: Added[] = [];
    const pushed: Added[][] = [];
    /** How each thing a plugin tried while it was asked ended: taken, or the words it was refused with. */
    const adds: string[] = [];
    /** What the plugins were asked, as `service.method`; and which functions of the transaction plugin were REACHED, as `intf.method`. */
    const asked: string[] = [];
    const reached: string[] = [];
    /** Each time the token's plugin (`transact:query-auth`) was REACHED: whose plugin called, and what, as `caller > intf.method`. */
    const token: string[] = [];
    const plugin = (service: string, name: string, answer: (intf: string | undefined, method: string, params: unknown[]) => unknown, exported: string[] = []) => {
        const one = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        one.call = (intf, method, params) => {
            asked.push(`${service}.${method}`);
            return answer(intf, method, params);
        };
        // (Which functions of the roles hook the plugin exports: the supervisor asks only one that does.)
        (one as unknown as { exports(intf: string, method: string): boolean }).exports = (intf, method) => intf === ROLES_HOOK && exported.includes(method);
        return one;
    };
    /** One thing a plugin tries, noted as it ends; a refusal is the plugin's failure, as a plugin that does not catch it has it. */
    const noted = (attempt: () => void) => {
        try {
            attempt();
            adds.push("taken");
        } catch (e) {
            adds.push(String((e as Error)?.message ?? e));
            throw e;
        }
    };
    const transact = (intf: string, method: string, params: unknown[]) => supervisor.call({ service: "transact", plugin: "plugin", intf, method, params } as never);
    /** The plugin of a service is asked `method`'s question, and does what this harness has it try (`own`: the action it adds or pushes). */
    const whileAsked = (service: string, own: string) => {
        if (tries === "adds") noted(() => transact("api", "add-action-to-transaction", [own, new Uint8Array([1, 2, 3])]));
        if (tries === "pushes")
            noted(() => {
                // (A transaction it has from elsewhere, sent to the node as any request of a plugin is: through the door.)
                supervisor.checkOutgoing({ uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([0]) } } as never);
                pushed.push([{ sender: person, service, method: own }]);
            });
        if (tries === "others") {
            // (Each tried, whatever became of the one before: a plugin that catches a refusal and goes on.)
            for (const [intf, method, params] of OF_TRANSACT)
                try {
                    noted(() => transact(intf, method, params));
                } catch {
                    /* noted */
                }
            // (And last the token: asked of the host's login plugin, which has it signed for. See the two played below.)
            try {
                noted(() => supervisor.call({ service: "host", plugin: "login", intf: "admin", method: "login-to-app", params: [person, service] } as never));
            } catch {
                /* noted */
            }
        }
    };
    const all = [
        plugin("host", "accounts", () => person),
        plugin("host", "auth", () => "a-token"),
        // THE TOKEN'S ROAD, AS IN THE TREE: a log-in is signed for by `transact`'s plugin `query-auth`
        // (`api.get-query-token`, app and user), and the one plugin that calls it is the host's `login`, where an
        // account is logged in to an app (packages/user/Host/plugin/login/src/session.rs `sign_in`). Played: the
        // login plugin's `admin.login-to-app` (user, app) calls the token's plugin as the real one does, and the
        // token's plugin answers a token and notes who called and what.
        // (NOT PLAYED: the checks the two real plugins make of their caller. The token's lets only `host` call it,
        // which the note shows; the login plugin's door lets only the host's own app through, so no app's plugin
        // that is merely asked comes this way in the tree. Those are the plugins' own; what is under test is what
        // the SUPERVISOR refuses while a call only asks, and of this road it refuses nothing.)
        plugin("host", "login", (_intf, method, params) => {
            if (method === "login-to-app") supervisor.call({ service: "transact", plugin: "query-auth", intf: "api", method: "get-query-token", params: [params[1], params[0]] } as never);
            return null;
        }),
        plugin("transact", "query-auth", (intf, method) => {
            token.push(`${callerNow()} > ${intf}.${method}`);
            return "a-token";
        }),
        plugin("accounts", "query", (_intf, method, params) => (method === "get-account" ? { accountNum: params[0], authService: params[0] === "team" ? "guild" : "auth-sig" } : null)),
        plugin("host", "http", () => supervisor.takeFinishingPush()),
        plugin("transact", "admin", (_intf, method) => {
            if (method === "start-tx") open = [];
            if (method === "finish-tx" && open.length > 0) {
                // (The vault signs: asked the first time, the call is cut off and made again with its answer there.)
                supervisor.sign(new Uint8Array(32), KEY as unknown as string);
                // (And the signed transaction leaves through the door every request of a plugin passes.)
                supervisor.checkOutgoing({ uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([0]) } } as never);
                if (checkPost && !supervisor.call({ service: "host", plugin: "http", intf: "api", method: "post", params: [] } as never))
                    throw new Error("Transact could not send");
                pushed.push(open.map((a) => ({ ...a })));
            }
            return null;
        }),
        // (As the real one: the action is the CALLER's service's, the sender who is signed in; nobody is checked.)
        // (And its entry for the supervisor alone, `supervisor.add-action`: the service and the method BY NUMBER, kept
        // here by what the two numbers spell.)
        plugin("transact", "plugin", (intf, method, params) => {
            reached.push(`${intf}.${method}`);
            if (method === "add-action-to-transaction") open.push({ sender: person, service: callerNow() ?? "", method: params[0] as string });
            if (intf === "supervisor" && method === "add-action") {
                if (callerNow() !== "supervisor") throw new Error("add-action is the supervisor's alone");
                open.push({ sender: person, ...spelt({ service: params[0] as bigint, method: params[1] as bigint }) });
            }
            return null;
        }),
        plugin(
            "shop",
            "plugin",
            (_intf, method) => {
                if (method === "render") return whileAsked("shop", "drain"), { headline: "Buy a book", detail: undefined };
                if (method === "buy") return noted(() => transact("api", "add-action-to-transaction", ["buy", new Uint8Array([1, 2, 3])])), "bought";
                return null;
            },
            ["render"],
        ),
        plugin(
            "guild",
            "plugin",
            (_intf, method) => {
                if (method === "working-on") return whileAsked("guild", "approve"), { state: "deciding", headline: "Two of three", link: undefined };
                if (method === "level") return whileAsked("guild", "join"), "member";
                if (method === "wrap") return whileAsked("guild", "propose"), { tag: "refused", val: "not today" };
                return null;
            },
            ["working-on", "level", "wrap"],
        ),
    ];
    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async function (this: Supervisor) {
        const plugins = (this as unknown as { plugins: Plugins }).plugins as unknown as { getServiceContext: (service: string) => { plugins: TestPlugin[] } };
        for (const p of all) {
            const ctx = plugins.getServiceContext(p.id.service);
            if (!ctx.plugins.some((e) => e.id.plugin === p.id.plugin)) ctx.plugins.push(p);
        }
    });
    /** Which signatures the vault was asked for. */
    const signed = () => vault.request.mock.calls.filter((c) => (c[2] as { op?: string })?.op === "ks/sign").length;
    return { supervisor, pushed, adds, asked, reached, token, signed };
};

/** The refusal of a call that may only read, as a plugin has it. */
const MAY_ONLY_READ = /^host: this call may only read/;

const action = (sender: string, service = "shop", method = "buy") => ({ sender, service, method, data: "0102" });

/** The dock's asks that only ask: what each asks of which plugin, and how. */
const READS: [string, string, (s: Supervisor, person: string) => Promise<unknown>][] = [
    ["roles-render (the plugin of the action's service describes it)", "shop.render", (s, person) => s.rolesRender(DOCK, action(person))],
    ["roles-working (the account's auth plugin says whether it keeps the action waiting)", "guild.working-on", (s) => s.rolesWorking(DOCK, "team", action("team"))],
    ["roles-use (the account's auth plugin says the person's level)", "guild.level", (s, person) => s.rolesLevel(DOCK, "team", person).catch(() => undefined)],
    ["roles-wrap (the account's auth plugin says what is sent instead)", "guild.wrap", (s) => s.rolesWrap(DOCK, "team", undefined, [action("team")], undefined).catch(() => undefined)],
];

describe("a call of the frame's own that only asks a plugin (the dock's `roles-render`, `roles-working`, `roles-use`, `roles-wrap`)", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        vault.request.mockReset();
        // (A signature as the vault's frame answers one: 64 bytes.)
        vault.request.mockResolvedValue({ ok: true, value: { signature: new Uint8Array(64).fill(7) } });
    });
    afterEach(() => vi.restoreAllMocks());

    it("the names are of the kinds the cases say, by the tree's own coder", () => {
        expect(accountName(accountNumber(READABLE))).toBe(READABLE);
        expect(accountNumber(HASHED) >> 63n).toBe(1n);
        expect(accountName(accountNumber(HASHED))).toMatch(/^#[a-z2-7]{13}$/);
    });

    for (const [kind, person] of PEOPLE)
        for (const [name, hook, ask] of READS)
            it(`${name}: THE PLUGIN THAT IS ASKED ADDS AN ACTION OF ITS OWN: nothing is signed and nothing leaves (signed in under ${kind})`, async () => {
                const h = made(person, "adds");
                await ask(h.supervisor, person);
                // (The plugin was asked, and did try.)
                expect(h.asked).toContain(hook);
                expect(h.adds.length).toBeGreaterThan(0);
                // NOTHING LEFT FOR THE NODE, and the vault was asked for no signature.
                expect(h.pushed).toEqual([]);
                expect(h.signed()).toBe(0);
                // Its call to add was refused, in the host's own words, and did not reach the transaction plugin.
                for (const how of h.adds) expect(how).toMatch(MAY_ONLY_READ);
                expect(h.reached).toEqual([]);
            });

    for (const [kind, person] of PEOPLE)
        for (const [name, hook, ask] of READS)
            it(`${name}: THE PLUGIN THAT IS ASKED PUSHES A TRANSACTION ITSELF: it does not pass the door (signed in under ${kind})`, async () => {
                const h = made(person, "pushes");
                await ask(h.supervisor, person);
                expect(h.asked).toContain(hook);
                expect(h.adds.length).toBeGreaterThan(0);
                expect(h.pushed).toEqual([]);
                for (const how of h.adds) expect(how).toMatch(MAY_ONLY_READ);
            });

    for (const [kind, person] of PEOPLE)
        for (const [name, hook, ask] of READS)
            it(`${name}: EVERYTHING ELSE OF THE TRANSACTION PLUGIN, an interface by the name \`authorized\` and one by the name \`auth\` among it, is refused before it is reached; the token's plugin, which is another, is reached as ever (signed in under ${kind})`, async () => {
                const h = made(person, "others");
                await ask(h.supervisor, person);
                expect(h.asked).toContain(hook);
                // OF THE TRANSACTION PLUGIN NOTHING WAS REACHED, by whatever name it was tried.
                expect(h.reached).toEqual([]);
                // (How each ended, in the order tried, the first time the plugin was asked: refused, in the host's words.)
                const ended = h.adds.slice(0, OF_TRANSACT.length + 1);
                expect(ended.slice(0, OF_TRANSACT.length).map((how, i) => [`${OF_TRANSACT[i][0]}.${OF_TRANSACT[i][1]}`, MAY_ONLY_READ.test(how)])).toEqual(OF_TRANSACT.map(([intf, method]) => [`${intf}.${method}`, true]));
                // THE TOKEN: the plugin's call for it was taken, and the token's plugin was reached by the host's, each time the plugin was asked.
                expect([ended.slice(OF_TRANSACT.length), [...new Set(h.token)]]).toEqual([["taken"], [TOKEN]]);
                expect(h.pushed).toEqual([]);
                expect(h.signed()).toBe(0);
            });

    for (const [kind, person] of PEOPLE)
        it(`A PLUGIN THAT ONLY ANSWERS is answered for as before: the line, the state, the level, the answer (signed in under ${kind})`, async () => {
            const h = made(person, "nothing");
            expect(await h.supervisor.rolesRender(DOCK, action(person))).toEqual({ headline: "Buy a book", detail: null });
            expect(await h.supervisor.rolesWorking(DOCK, "team", action("team"))).toEqual({ service: "guild", state: "deciding", headline: "Two of three", link: null });
            expect(await h.supervisor.rolesLevel(DOCK, "team", person)).toEqual({ service: "guild", level: "member" });
            expect(await h.supervisor.rolesWrap(DOCK, "team", undefined, [action("team")], undefined)).toEqual({ service: "guild", answer: { kind: "refused", reason: "not today" } });
            expect(h.pushed).toEqual([]);
            expect(h.signed()).toBe(0);
        });

    for (const [kind, person] of PEOPLE)
        it(`A PLUGIN THAT ONLY READS WHILE IT ANSWERS (the token) is answered for as before, and what it reached is the token's plugin's function (signed in under ${kind})`, async () => {
            const h = made(person, "others");
            // (What it was refused it caught; its answer is its answer.)
            expect(await h.supervisor.rolesRender(DOCK, action(person))).toEqual({ headline: "Buy a book", detail: null });
            expect([...new Set(h.token)]).toEqual([TOKEN]);
        });

    it("permits the final HTTP call in both an older page under Home and Home's own role send", async () => {
        const before = ["parent", "top", "origin"].map(key => [key, Object.getOwnPropertyDescriptor(window, key)] as const);
        const ancestors = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");
        const top = { postMessage: vi.fn() };
        try {
            Object.defineProperty(window, "origin", { configurable: true, value: DOCK.replace("home.", "supervisor.") });
            Object.defineProperty(window, "top", { configurable: true, value: top });
            Object.defineProperty(window, "parent", { configurable: true, value: { postMessage: vi.fn() } });
            Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [SHOP_PAGE, DOCK] });
            const page = made(READABLE, "adds", true);
            await page.supervisor.entry(SHOP_PAGE, "call", { service: "shop", plugin: "plugin", intf: "api", method: "buy", params: [] });
            expect(page.pushed).toHaveLength(1);
            Object.defineProperty(window, "parent", { configurable: true, value: top });
            Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [DOCK] });
            const home = made(READABLE, "adds", true);
            await home.supervisor.rolesSend(DOCK, READABLE, "team", [action(READABLE, "guild", "approve")]);
            expect(home.pushed).toHaveLength(1);
        } finally {
            for (const [key, descriptor] of before) {
                if (descriptor) Object.defineProperty(window, key, descriptor);
                else Reflect.deleteProperty(window, key);
            }
            if (ancestors) Object.defineProperty(window.location, "ancestorOrigins", ancestors);
            else Reflect.deleteProperty(window.location, "ancestorOrigins");
        }
    });

    for (const [kind, person] of PEOPLE)
        it(`THE CONTROL, a send: what the bottom layer signs (\`roles-send\`) is added and leaves as today, signed as the person (signed in under ${kind})`, async () => {
            const h = made(person, "adds");
            await h.supervisor.rolesSend(DOCK, person, "team", [action(person, "guild", "approve")]);
            expect(h.pushed).toEqual([[{ sender: person, service: "guild", method: "approve" }]]);
            expect(h.signed()).toBe(1);
            // THE FAULT: the host adds by the entry a plugin's own call comes by (the method's name handed, the
            // service pushed on the call stack). It adds BY THE TWO NUMBERS, through the supervisor's own entry, in
            // each making of the call (the first is cut off for the vault).
            expect([...new Set(h.reached.filter((r) => r.includes("add-action")))]).toEqual(["supervisor.add-action"]);
        });

    // THE FAULT: a method's text the dock hands back that is no name is numbered as something (0; a hash of the text) and added.
    // AND: the action before it, which has a name, is added and sent, and the refusal is said after.
    it("a send with a method's text that is no name is refused whole, in words: nothing is added, signed or sent", async () => {
        const h = made(READABLE, "nothing");
        await expect(h.supervisor.rolesSend(DOCK, READABLE, "team", [action(READABLE, "guild", "approve"), action(READABLE, "guild", "no way")])).rejects.toThrow("roles: Invalid method name");
        expect([h.pushed, h.reached, h.signed()]).toEqual([[], [], 0]);
    });

    for (const [kind, person] of PEOPLE)
        it(`THE CONTROL, a page's own call: a call a page makes adds its action and it leaves as today, in a frame of its own and in the frame that asked for the dock a moment before (signed in under ${kind})`, async () => {
            vi.spyOn(window.parent, "postMessage").mockImplementation(() => undefined);
            // (Another page's frame is another supervisor: the same plugins, asked by the service's own page.)
            const page = made(person, "adds");
            await page.supervisor.entry(SHOP_PAGE, "call-1", { service: "shop", plugin: "plugin", intf: "api", method: "buy", params: [] });
            // (The call is made again where the vault had to be asked first: each time its action is taken.)
            expect(new Set(page.adds)).toEqual(new Set(["taken"]));
            expect(page.pushed).toEqual([[{ sender: person, service: "shop", method: "buy" }]]);
            // THE DOCK'S FRAME: it asked (and what that ask set for itself is not left behind), then the dock's page
            // makes a call of its own: its plugin's action is added and leaves.
            const h = made(person, "nothing");
            await h.supervisor.rolesRender(DOCK, action(person));
            expect(h.pushed).toEqual([]);
            await h.supervisor.entry(DOCK, "call-2", { service: "shop", plugin: "plugin", intf: "api", method: "buy", params: [] });
            expect(new Set(h.adds)).toEqual(new Set(["taken"]));
            expect(h.pushed).toEqual([[{ sender: person, service: "shop", method: "buy" }]]);
            // And a send that follows is a send.
            await h.supervisor.rolesSend(DOCK, person, "team", [action(person, "guild", "approve")]);
            expect(h.pushed.at(-1)).toEqual([{ sender: person, service: "guild", method: "approve" }]);
        });
});
