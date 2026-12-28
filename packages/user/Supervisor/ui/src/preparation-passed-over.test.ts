// A KEPT TOKEN THE NODE PASSED OVER IS GIVEN UP IN THE PREPARATION OF A CALL, AND THE PREPARATION'S QUESTION IS ASKED
// ONCE MORE (supervisor.ts `doPreload`, `authServices`; gofractally/psibase#3440).
//
// Before a plugin is called the supervisor asks the node one question through `accounts:plugin` (which auth services
// the accounts connected on this device have). The request goes out UNDER THE TOKEN host:auth KEEPS for the host the
// call is made as. Where the node no longer takes that token and nobody else pays for the request, the node refuses
// it: a 401 with its sign that the token was passed over. The preparation failed, and with it every call from the
// sign-in page, the log-in among them: the one call that would have replaced the token.
//
// So, in a call the supervisor makes AS ITS OWN PAGE (the sign-in page's; and the frame's own calls under an app's
// page: `seedFromVault`'s take-up, `seedFromDock`'s log-in under the dock, and `arrivedAs` in an app's entering
// page): where, during that one question, the plugins' host heard the node's sign on the answer to a request under
// that very token, host:login is asked to give the token up (`forget-passed-over-for`), the token is read anew, and
// the question is asked ONCE more, as whoever the page then is. WHETHER THE QUESTION FAILED OR WAS ANSWERED: at a door
// that answers everybody the request under a token that is over is served as nobody's, a 200 with the sign, and
// that answer is nobody's, not the preparation's. Nothing else teaches anything: not a bare 401, not another
// caller's page, not a prompt's embedder; and an older host:login, which has no such function, leaves everything as
// it was.
//
// WHAT IS REAL HERE AND WHAT IS PLAYED. Real: the class with its `entry`, `lockedEntry`, `seedFromVault`,
// `seedFromDock`, `arrivedAs` and `doPreload` (no line of the preparation is replaced), the plugins' host that sends
// a plugin's request (plugin/plugin-host.ts) and the reader of the node's sign (host/passed-over.ts). Played: the
// loader (nothing is downloaded: the plugins stand where it would put them, before the call), the plugins, the
// vault's frame, and the browser's request, which is the node.
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { isFunctionCallResponse } from "@psibase/common-lib/messaging";

import { saveGuestSession } from "./guest-session";
import { PluginHost, chainMoved } from "./plugin/plugin-host";
import { markSigned } from "./signed-mark";

/** Each plugin the loader was told to have ready, in order, as "<service>:<plugin>". */
const tracked = vi.hoisted(() => ({ ids: [] as string[] }));
vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins(ids: { service: string; plugin: string }[]) {
            for (const id of ids) tracked.ids.push(`${id.service}:${id.plugin}`);
        }
        async processPlugins() {}
        async awaitReady() {}
    },
}));

/** What the loader's downloads (`setQueryToken`) and the page's events (`ownEventsTokenIs`) were told the token is, in order. */
const told = vi.hoisted(() => ({ loader: [] as (string | undefined)[], events: [] as (string | undefined)[] }));
vi.mock("./own-events", async (original) => ({ ...(await original<typeof import("./own-events")>()), ownEventsTokenIs: (token: string | undefined) => void told.events.push(token) }));
// (The app of an origin is read by the frame's own rule, host/origin.ts. `isEmbedded`: the frame asks host:prompt
// whether a prompt is open, and the played plugin says so or says none, as for the sign-in page.)
vi.mock("./utils", async () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: true,
    setQueryToken: (token: string | undefined) => void told.loader.push(token),
    serviceFromOrigin: (await import("./host/origin")).serviceFromOrigin,
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

// (Nothing is asked for ahead: the plugins are played.)
vi.mock("./plugin/prefetch", async (original) => ({ ...(await original<typeof import("./plugin/prefetch")>()), fetchLastUsed: () => undefined }));

/** The vault's frame beside this one: what it answers to `ks/held`, and each thing asked of it. */
const vault: { holds: unknown; asked: unknown[] } = { holds: undefined, asked: [] };
vi.mock("./vault-client", () => ({
    vaultRequest: async (_caller: string, _plugin: string, request: unknown) => {
        vault.asked.push(request);
        return vault.holds === undefined ? { ok: false } : { ok: true, value: vault.holds };
    },
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));

/** The record this document sees under the sign-in pages' name, read as the sign-in pages' own code reads it for an app. */
vi.mock("./sign-in/device", () => ({
    accountFor: (app: string) => (JSON.parse(window.localStorage.getItem("psibase.accounts.v1") ?? "{}") as { apps?: Record<string, string> }).apps?.[app],
    rememberChoice: () => undefined,
}));

const SUPERVISOR = "https://supervisor.psibase.localhost";
const SHOP = "https://shop.psibase.localhost";
/** The accounts service's query door: where the preparation's question goes. */
const QUESTION = "https://accounts.psibase.localhost/graphql";
/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';
/** The token host:auth keeps for the host a call is made as; the page's own session's; one another tab's log-in kept since. */
const KEPT = "kept-token";
const PAGES = "page-token";
const RENEWED = "renewed-token";

type Answer = { status: number; challenges?: string };
const ANSWERED: Answer = { status: 200 };
const BARE: Answer = { status: 401 };
const PASSED_OVER: Answer = { status: 401, challenges: SIGN };
/** Answered all the same, as nobody's request: the token was passed over at a door that answers everybody. */
const ANSWERED_AS_NOBODYS: Answer = { status: 200, challenges: SIGN };

type World = {
    /** Who host:accounts says is logged in to an app. */
    users: Record<string, string>;
    /** host:auth's rows, as "<account> at <app>": the token kept there. */
    rows: Record<string, string>;
    /** The prompt that is open, as host:prompt says it (null: none, as for the sign-in page). */
    prompt: { activeApp: string } | null;
    /** An older host:login: it has no `forget-passed-over-for`. */
    older: boolean;
    /** host:login has the function, and it fails when called. */
    failing: boolean;
    /** What happens between the supervisor's read of the kept token and the plugin's first request (another tab's doing). */
    meanwhile?: () => void;
    /** What the node answers a request, by the `Authorization` it came under (undefined: none). */
    node: (authorization: string | undefined) => Answer;
    /** The auth services an answered question names, by which asking it was (none set: none). */
    services?: (asking: number) => string[];
};

/** THE NODE AS IT IS FOR A TOKEN THAT IS OVER, with nobody else paying: refused with the sign under the kept token, answered under the page's own session, refused bare under none. */
const tokenIsOver = (authorization: string | undefined): Answer => (authorization === `Bearer ${KEPT}` ? PASSED_OVER : authorization === `Bearer ${PAGES}` ? ANSWERED : BARE);
/** THE SAME TOKEN AT A DOOR THAT ANSWERS EVERYBODY: answered under the kept token too, as nobody's request and with the sign; answered under any other and under none. */
const answersEverybody = (authorization: string | undefined): Answer => (authorization === `Bearer ${KEPT}` ? ANSWERED_AS_NOBODYS : ANSWERED);
/** The auth services each asking is answered: told apart by which asking it was. */
const byAsking = (asking: number) => [`auth-of-asking-${asking}`];
/** The auth services' plugins the loader was told to have ready. */
const loaded = () => tracked.ids.filter((id) => id.startsWith("auth-of-asking-"));

/**
 * A supervisor with the played plugins in their places. ALICE IS LOGGED IN TO THE SUPERVISOR'S HOST, and host:auth
 * keeps `KEPT` for her there (and other tokens at two apps); `set`: what a test has otherwise.
 */
const made = (set: Partial<World> = {}) => {
    const world: World = {
        users: { supervisor: "alice" },
        rows: { "alice at supervisor": KEPT, "alice at shop": "shop-token", "alice at tokens": "tokens-token" },
        prompt: null,
        older: false,
        failing: false,
        node: tokenIsOver,
        ...set,
    };
    const supervisor = new Supervisor();
    /** Each request the node saw, in order: the `Authorization` it came under, and what it asked (method, address, body). */
    const seen: { authorization: string | undefined; asked: string }[] = [];
    /** Each time host:login was asked to give a token up: the app and the token. */
    const gaveUp: unknown[][] = [];
    /** Each call of a function a page asked for (never one of the supervisor's own reads). */
    const called: string[] = [];
    let askings = 0;

    /** The browser's request, played: the node. */
    class PlayedXhr {
        status = 0;
        responseText = "";
        withCredentials = false;
        private method = "";
        private uri = "";
        private sent: Record<string, string> = {};
        private answer: Answer = { status: 0 };
        open(method: string, uri: string) {
            this.method = method;
            this.uri = uri;
        }
        overrideMimeType() {}
        setRequestHeader(name: string, value: string) {
            this.sent[name.toLowerCase()] = value;
        }
        send(body: string | null) {
            seen.push({ authorization: this.sent.authorization, asked: `${this.method} ${this.uri} ${body ?? ""}` });
            this.answer = world.node(this.sent.authorization);
            this.status = this.answer.status;
            this.responseText = this.answer.status === 200 ? '{"data":{"getAccounts":[]}}' : "";
        }
        getResponseHeader(name: string) {
            const asked = name.toLowerCase();
            if (asked === "www-authenticate") return this.answer.challenges ?? null;
            return asked === "content-type" && this.answer.status === 200 ? "application/json" : null;
        }
        getAllResponseHeaders() {
            const type = this.answer.status === 200 ? "content-type: application/json\r\n" : "";
            const challenges = this.answer.challenges ? `www-authenticate: ${this.answer.challenges}\r\n` : "";
            return `content-length: ${this.responseText.length}\r\n${type}${challenges}`;
        }
    }
    vi.stubGlobal("XMLHttpRequest", PlayedXhr);

    /** The app a call is made as: the bottom of the host's own stack (the embedder under a prompt). */
    const activeApp = () => supervisor.getServiceStack()[0];
    const keptAt = (app: string): string | undefined => (world.users[app] === undefined ? undefined : world.rows[`${world.users[app]} at ${app}`]);
    const plugin = (service: string, name: string, answer: (method: string, params: unknown[]) => unknown, exported: (intf: string, method: string) => boolean = () => true) => {
        const one = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        one.call = (_intf, method, params) => answer(method, params);
        (one as unknown as { exports(intf: string, method: string): boolean }).exports = exported;
        return one;
    };
    const unexpected = (what: string): never => {
        throw new Error(`the played plugins have no ${what}`);
    };
    /** The plugins' host as a plugin has it: a request it is handed is sent by the real code. */
    const host = new PluginHost(supervisor);
    const all = [
        plugin("host", "accounts", (method) => (method === "get-current-user" ? world.users[activeApp()] : unexpected(method))),
        // (As the real one: the token kept for that account at that app. A page's own question here is for `tokens`,
        // which no call here is made as: so it is told apart from the supervisor's own read.)
        plugin("host", "auth", (method, params) => {
            if (method !== "get-active-query-token") return unexpected(method);
            const [app, user] = params as string[];
            if (app === "tokens") called.push(`host:auth ${method}(${params.join(", ")})`);
            return world.rows[`${user} at ${app}`];
        }),
        plugin("host", "prompt", (method) => (method === "get-active-prompt" ? world.prompt : unexpected(method))),
        // (As the real one with host:http under it: the question is a POST to the accounts service under the token
        // host:auth keeps for the ACTIVE app and the account logged in to it, with no `Authorization` where it keeps
        // none; an answer that is not a 200 is the plugin's failure, in words. Here the words say which asking it was.)
        plugin("accounts", "plugin", (method) => {
            if (method !== "get-auth-services") return unexpected(method);
            const nth = ++askings;
            if (nth === 1) world.meanwhile?.();
            const token = keptAt(activeApp());
            const headers = [{ key: "Content-Type", value: "application/json" }, ...(token === undefined ? [] : [{ key: "Authorization", value: `Bearer ${token}` }])];
            const answer = host.bridge["supervisor:bridge/intf"].sendRequest({ uri: QUESTION, method: "POST", headers, body: { tag: "json", val: '{"query":"{ getAccounts }"}' } } as never, false) as { status: number };
            if (answer.status !== 200) throw { code: 0, producer: { service: "accounts", plugin: "plugin" }, message: `asking ${nth}: the node answered ${answer.status}` };
            return world.services?.(nth) ?? [];
        }),
        // (As the real one: the account is the one logged in to THAT app, and its row goes only where it holds that very token.)
        plugin(
            "host",
            "login",
            (method, params) => {
                if (method !== "forget-passed-over-for") {
                    called.push(`host:login ${method}(${params.join(", ")})`);
                    return `${method} said`;
                }
                gaveUp.push(params);
                if (world.older) throw new Error("Unrecognized call: admin:forget-passed-over-for");
                if (world.failing) throw new Error("host:login failed");
                const [app, token] = params as string[];
                const user = world.users[app];
                if (user === undefined || world.rows[`${user} at ${app}`] !== token) return false;
                delete world.rows[`${user} at ${app}`];
                return true;
            },
            (intf, method) => intf === "admin" && !(world.older && method === "forget-passed-over-for"),
        ),
        plugin("shop", "plugin", (method) => {
            called.push(`shop:plugin ${method}`);
            return `${method} said`;
        }),
        plugin("transact", "admin", () => null),
    ];
    const contexts = (supervisor as unknown as { plugins: { getServiceContext: (service: string) => { plugins: TestPlugin[] } } }).plugins;
    for (const one of all) contexts.getServiceContext(one.id.service).plugins.push(one);

    const replies = new Map<string, unknown>();
    vi.spyOn(window.parent, "postMessage").mockImplementation((data: unknown) => {
        if (isFunctionCallResponse(data)) replies.set(data.id, data.result);
    });
    /** A page at `origin` calls a plugin's function: what the page is answered. */
    const call = async (origin: string, service: string, name: string, intf: string, method: string, params: unknown[] = []): Promise<unknown> => {
        await supervisor.entry(origin, "the-call", { service, plugin: name, intf, method, params } as never);
        if (!replies.has("the-call")) throw new Error("the page was not answered");
        return replies.get("the-call");
    };
    /** The `Authorization` of each request the node saw, in order, but for those under another host's own token (`but`). */
    const under = (...but: string[]) => seen.map((one) => one.authorization).filter((authorization) => authorization === undefined || !but.includes(authorization));
    return { supervisor, world, seen, gaveUp, called, call, under };
};

/** The words a page is answered a failure with (undefined: it was not answered a failure). */
const failure = (reply: unknown): string | undefined => ((reply as { name?: string } | null)?.name === "PluginErrorObject" ? (reply as { message: string }).message : undefined);

const top = Object.getOwnPropertyDescriptor(window, "top");
const origin = Object.getOwnPropertyDescriptor(window, "origin");
const above = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");

beforeEach(() => {
    window.location.href = `${SUPERVISOR}/`;
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.spyOn(console, "log").mockImplementation(() => {});
    // (No request here is answered out of what one before it was answered.)
    chainMoved();
    told.loader = [];
    told.events = [];
    tracked.ids = [];
    vault.holds = undefined;
    vault.asked.length = 0;
});
afterEach(() => {
    vi.restoreAllMocks();
    // (The cookie by a date long past: this test document keeps one whose life ended within the same millisecond until its clock moves.)
    document.cookie = "SIGNED=1; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
    window.localStorage.clear();
    if (top) Object.defineProperty(window, "top", top);
    else delete (window as unknown as { top?: unknown }).top;
    if (origin) Object.defineProperty(window, "origin", origin);
    if (above) Object.defineProperty(window.location, "ancestorOrigins", above);
    else delete (window.location as unknown as { ancestorOrigins?: unknown }).ancestorOrigins;
});

/** The sign-in page has a session of its own, good for a day. */
const pageHasSession = () => saveGuestSession({ token: PAGES, guest: "00", exp: Math.floor(Date.now() / 1000) + 86_400, publicKey: "", credentialId: "" });

describe("the sign-in page's call, where the token kept for the supervisor's host is over", () => {
    it.each([
        ["forget-account (the press that signs out of this browser)", "host", "login", "admin", "forget-account", ["alice"], "forget-account said", "host:login forget-account(alice)"],
        ["get-active-query-token (the page reads the token kept for an app)", "host", "auth", "api", "get-active-query-token", ["tokens", "alice"], "tokens-token", "host:auth get-active-query-token(tokens, alice)"],
        ["adopt-vault-account-for (the log-in by name and passkey)", "host", "login", "admin", "adopt-vault-account-for", ["supervisor", "alice"], "adopt-vault-account-for said", "host:login adopt-vault-account-for(supervisor, alice)"],
    ])("%s: THE QUESTION IS REFUSED WITH THE SIGN UNDER THE KEPT TOKEN, THE TOKEN IS GIVEN UP, THE SAME QUESTION IS ANSWERED UNDER THE PAGE'S OWN SESSION, and the call is made", async (_what, service, name, intf, method, params, said, noted) => {
        pageHasSession();
        const t = made();
        const reply = await t.call(SUPERVISOR, service, name, intf, method, params);
        // THE NODE SAW TWO REQUESTS AND NO THIRD: under the kept token, then under the page's own session; the same question both times.
        expect(t.under()).toEqual([`Bearer ${KEPT}`, `Bearer ${PAGES}`]);
        expect(t.seen[1].asked).toBe(t.seen[0].asked);
        expect(t.seen[0].asked).toMatch(new RegExp(`^POST ${QUESTION} `));
        // THE GIVE-UP: asked once, for the supervisor's host and that very token; the row is gone, and no other.
        expect(t.gaveUp).toEqual([["supervisor", KEPT]]);
        expect(t.world.rows).toEqual({ "alice at shop": "shop-token", "alice at tokens": "tokens-token" });
        // THE TOKEN WAS READ ANEW: the loader's downloads and the page's events no longer go under the dead one.
        expect(told).toEqual({ loader: [KEPT, undefined], events: [KEPT, undefined] });
        // THE CALL: made once, and its answer is the page's.
        expect({ called: t.called, reply }).toEqual({ called: [noted], reply: said });
        // NOBODY LISTENS ANY MORE: the plugins' host is heard for the preparation's one question only.
        expect(t.supervisor.tokenPassedOver).toBeUndefined();
    });

    it("A BARE 401 UNDER THE KEPT TOKEN teaches nothing: one request, the row stands, nothing is given up, the page is answered the failure, and nobody listens any more", async () => {
        pageHasSession();
        const t = made({ node: () => BARE });
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], called: t.called, failure: failure(reply), listening: t.supervisor.tokenPassedOver }).toEqual({
            under: [`Bearer ${KEPT}`],
            gaveUp: [],
            kept: KEPT,
            called: [],
            failure: "asking 1: the node answered 401",
            listening: undefined,
        });
    });

    it("REFUSED A SECOND TIME, BARE (the page has no session of its own): exactly two requests, the second failure is the page's, and the row is gone", async () => {
        const t = made();
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], called: t.called, failure: failure(reply) }).toEqual({
            under: [`Bearer ${KEPT}`, undefined],
            gaveUp: [["supervisor", KEPT]],
            kept: undefined,
            called: [],
            failure: "asking 2: the node answered 401",
        });
    });

    it("REFUSED A SECOND TIME WITH THE SIGN, under the page's own session: exactly two requests, the second failure is the page's, nothing more is given up", async () => {
        pageHasSession();
        const t = made({ node: () => PASSED_OVER });
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], called: t.called, failure: failure(reply) }).toEqual({
            under: [`Bearer ${KEPT}`, `Bearer ${PAGES}`],
            gaveUp: [["supervisor", KEPT]],
            kept: undefined,
            called: [],
            failure: "asking 2: the node answered 401",
        });
    });

    it.each([
        ["AN OLDER host:login, WHICH HAS NO SUCH FUNCTION (it is not called)", { older: true }, []],
        ["host:login HAS THE FUNCTION AND IT FAILS", { failing: true }, [["supervisor", KEPT]]],
    ])("%s: one request, the first failure is the page's, nothing is asked again and the row stands", async (_what, set, gaveUp) => {
        pageHasSession();
        const t = made(set);
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], called: t.called, failure: failure(reply) }).toEqual({
            under: [`Bearer ${KEPT}`],
            gaveUp,
            kept: KEPT,
            called: [],
            failure: "asking 1: the node answered 401",
        });
    });

    it("ANOTHER TOKEN THAN THE ONE THE SUPERVISOR READ IS REFUSED WITH THE SIGN (another tab's log-in kept it in between, and it is over too): nothing is learned of the token that was read; one request, nothing is given up, failure", async () => {
        pageHasSession();
        const t = made({ node: () => PASSED_OVER });
        t.world.meanwhile = () => void (t.world.rows["alice at supervisor"] = RENEWED);
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], called: t.called, failure: failure(reply) }).toEqual({
            under: [`Bearer ${RENEWED}`],
            gaveUp: [],
            kept: RENEWED,
            called: [],
            failure: "asking 1: the node answered 401",
        });
    });

    it("THE GIVE-UP ANSWERS FALSE (another tab's log-in kept a new token meanwhile): the question is still asked once more, under the token read anew, and the new row stands", async () => {
        pageHasSession();
        const t = made();
        // (The node refuses the old token; by then the row holds the new one, which the node takes.)
        t.world.node = (authorization) => {
            if (authorization === `Bearer ${KEPT}`) t.world.rows["alice at supervisor"] = RENEWED;
            return authorization === `Bearer ${RENEWED}` ? ANSWERED : tokenIsOver(authorization);
        };
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], read: told, called: t.called, reply }).toEqual({
            under: [`Bearer ${KEPT}`, `Bearer ${RENEWED}`],
            gaveUp: [["supervisor", KEPT]],
            kept: RENEWED,
            read: { loader: [KEPT, RENEWED], events: [KEPT, RENEWED] },
            called: ["host:login forget-account(alice)"],
            reply: "forget-account said",
        });
    });
});

// THE SIGN RIDES WHATEVER ANSWER THE REQUEST GETS. At a door that answers everybody the question under a token that
// is over is not refused: it is answered, as nobody's request, and the answer carries the sign. That answer was made
// for nobody, so it is not the preparation's: the token is given up and the question asked once more, as for a refusal.
describe("the sign-in page's call, where the question under the kept token is ANSWERED with the sign (a door that answers everybody)", () => {
    it("THE TOKEN IS GIVEN UP AND THE SAME QUESTION IS ASKED ONCE MORE under the page's own session; THE FIRST ANSWER IS NOT USED: the plugins made ready are those the second answer names", async () => {
        pageHasSession();
        const t = made({ node: answersEverybody, services: byAsking });
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), again: t.seen[1]?.asked === t.seen[0].asked, gaveUp: t.gaveUp, rows: t.world.rows, read: told, loaded: loaded(), called: t.called, reply, listening: t.supervisor.tokenPassedOver }).toEqual({
            // THE NODE SAW TWO REQUESTS AND NO THIRD: under the kept token, then under the page's own session; the same question both times.
            under: [`Bearer ${KEPT}`, `Bearer ${PAGES}`],
            again: true,
            // THE GIVE-UP: asked once, for the supervisor's host and that very token; the row is gone, and no other.
            gaveUp: [["supervisor", KEPT]],
            rows: { "alice at shop": "shop-token", "alice at tokens": "tokens-token" },
            // THE TOKEN WAS READ ANEW: the loader's downloads and the page's events no longer go under the dead one.
            read: { loader: [KEPT, undefined], events: [KEPT, undefined] },
            // WHAT THE FIRST ANSWER NAMED IS NOT MADE READY: it was nobody's answer.
            loaded: ["auth-of-asking-2:plugin"],
            called: ["host:login forget-account(alice)"],
            reply: "forget-account said",
            listening: undefined,
        });
    });

    it.each([
        ["AN OLDER host:login, WHICH HAS NO SUCH FUNCTION (it is not called)", { older: true }, []],
        ["host:login HAS THE FUNCTION AND IT FAILS", { failing: true }, [["supervisor", KEPT]]],
    ])("%s: one request, nothing is asked again, the row stands, and the first answer is the preparation's as it was before", async (_what, set, gaveUp) => {
        pageHasSession();
        const t = made({ ...set, node: answersEverybody, services: byAsking });
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], loaded: loaded(), called: t.called, reply }).toEqual({
            under: [`Bearer ${KEPT}`],
            gaveUp,
            kept: KEPT,
            loaded: ["auth-of-asking-1:plugin"],
            called: ["host:login forget-account(alice)"],
            reply: "forget-account said",
        });
    });

    it("ANSWERED UNDER THE KEPT TOKEN WITH NO SIGN (the token is a session): one request, the answer is used, nothing is given up", async () => {
        pageHasSession();
        const t = made({ node: () => ANSWERED, services: byAsking });
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, kept: t.world.rows["alice at supervisor"], loaded: loaded(), reply }).toEqual({
            under: [`Bearer ${KEPT}`],
            gaveUp: [],
            kept: KEPT,
            loaded: ["auth-of-asking-1:plugin"],
            reply: "forget-account said",
        });
    });
});

describe("where it is not a call the supervisor makes as its own page", () => {
    it("AN APP'S PAGE whose kept token the node refuses with the sign: one request, the row stands, nothing is given up, and the page is answered the failure", async () => {
        pageHasSession();
        const t = made({ users: { shop: "alice" }, rows: { "alice at shop": KEPT } });
        const reply = await t.call(SHOP, "shop", "plugin", "api", "buy");
        expect({ under: t.under(), gaveUp: t.gaveUp, rows: t.world.rows, called: t.called, failure: failure(reply) }).toEqual({
            under: [`Bearer ${KEPT}`],
            gaveUp: [],
            rows: { "alice at shop": KEPT },
            called: [],
            failure: "asking 1: the node answered 401",
        });
    });

    it("THE SUPERVISOR'S PAGE UNDER AN EMBEDDER (a prompt of an app's), the very token the supervisor read refused with the sign: one request, the rows stand, nothing is given up, failure", async () => {
        pageHasSession();
        // (The same text is kept for the embedder and for the supervisor's host: so only the embedder tells this case apart.)
        const rows = { "alice at supervisor": KEPT, "alice at shop": KEPT };
        const t = made({ prompt: { activeApp: "shop" }, users: { supervisor: "alice", shop: "alice" }, rows: { ...rows } });
        const reply = await t.call(SUPERVISOR, "host", "login", "admin", "forget-account", ["alice"]);
        expect({ under: t.under(), gaveUp: t.gaveUp, rows: t.world.rows, called: t.called, failure: failure(reply) }).toEqual({
            under: [`Bearer ${KEPT}`],
            gaveUp: [],
            rows,
            called: [],
            failure: "asking 1: the node answered 401",
        });
    });
});

// THE FRAME'S OWN CALLS UNDER AN APP'S PAGE. Three places make a call as this origin's own page with no page asking:
// `seedFromVault` (a sign-in taken up), `seedFromDock` (the app logged in as the dock's account, under the dock) and
// `arrivedAs` (a new account, in an app's entering page). Each is the supervisor's own call, so each gives up THE
// SUPERVISOR HOST'S row and no other. In all three the frame has no session of a page's own: the question asked
// once more goes out with no token, is refused bare, and the call fails as before.
describe("the frame's own calls under an app's page, made as its own page: THE SUPERVISOR HOST'S KEPT TOKEN IS REFUSED WITH THE SIGN", () => {
    const HOME = "https://home.psibase.localhost";
    /** The tokens kept for the app's host and the dock's are sessions; the supervisor host's is over. */
    const others = ["Bearer shop-token", "Bearer home-token"];
    const node = (authorization: string | undefined): Answer => (authorization !== undefined && others.includes(authorization) ? ANSWERED : tokenIsOver(authorization));

    it("`seedFromVault`'s take-up: that row is given up and the question goes once more, exactly once; no row of the app's host is touched, and on the failure nothing is signed or adopted", async () => {
        // THIS BROWSER IS SIGNED IN, and the frame under the shop's page sees the sign-in pages' storage: their mark,
        // and their record, which names alice for the shop. The plugins say bob is logged in to the shop; the vault's
        // frame says alice's keys were placed for it since. So the frame takes alice up, by a call of its own.
        // (ONE page above, so not under the dock: `seedFromDock`, which `seedFromVault` calls first, returns at its
        // first line and makes no call. Its call is the next test's.)
        markSigned(true);
        window.localStorage.setItem("psibase.accounts.v1", JSON.stringify({ apps: { shop: "alice" } }));
        Object.defineProperty(window, "top", { configurable: true, value: { name: "the shop's page" } });
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [SHOP] });
        vault.holds = { partition: true, accounts: ["alice"], at: 2000 };
        const t = made({ users: { supervisor: "alice", shop: "bob" }, rows: { "alice at supervisor": KEPT, "bob at shop": "shop-token" }, node });
        const reply = await t.call(SHOP, "shop", "plugin", "api", "buy");
        expect({ own: t.under(...others), gaveUp: t.gaveUp, rows: t.world.rows, called: t.called, vault: vault.asked, reply }).toEqual({
            // THE TAKE-UP'S OWN PREPARATION: refused with the sign under the supervisor host's kept token, then once
            // more with no token at all (refused bare), and no third. (The requests under the shop's token are the shop's page's.)
            own: [`Bearer ${KEPT}`, undefined],
            // THE ONE ROW, and only where it held that very token: the shop's row stands.
            gaveUp: [["supervisor", KEPT]],
            rows: { "bob at shop": "shop-token" },
            // ON THE FAILURE: nobody is adopted, and the vault's frame was asked who came back and for nothing else (no signature).
            called: ["shop:plugin buy"],
            vault: [{ op: "ks/held", app: "shop" }],
            reply: "buy said",
        });
    });

    it("`seedFromDock`'s log-in under the dock: that row is given up and the question goes once more, exactly once; no row of the app's host or of the dock's is touched, and on the failure nobody is logged in", async () => {
        // THE SHOP'S PAGE IS FRAMED BY THE DOCK'S (two pages above, the dock's at the top). The dock is logged in as
        // alice, the shop as bob: so the frame logs the shop in as alice, by a call of its own. (This browser's
        // sign-in mark is not set: `seedFromVault`, which went through `seedFromDock`, then makes no call of its own.)
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [SHOP, HOME] });
        const t = made({ users: { supervisor: "alice", home: "alice", shop: "bob" }, rows: { "alice at supervisor": KEPT, "alice at home": "home-token", "bob at shop": "shop-token" }, node });
        const reply = await t.call(SHOP, "shop", "plugin", "api", "buy");
        expect({ own: t.under(...others), gaveUp: t.gaveUp, rows: t.world.rows, called: t.called, vault: vault.asked, reply }).toEqual({
            // (The requests under the dock's token and the shop's are the reads of who each is logged in as, and the shop's page's.)
            own: [`Bearer ${KEPT}`, undefined],
            gaveUp: [["supervisor", KEPT]],
            rows: { "alice at home": "home-token", "bob at shop": "shop-token" },
            // ON THE FAILURE: `login-for` was not called, and the vault's frame was asked nothing.
            called: ["shop:plugin buy"],
            vault: [],
            reply: "buy said",
        });
    });

    it("`arrivedAs` in an app's entering page: that row is given up and the question goes once more, exactly once; no row of the app's host is touched, and on the failure nobody is adopted", async () => {
        // A NEW ACCOUNT, carol, has just been given the shop's session on the vault's own page; the frame in the
        // shop's entering page tells the plugins, by a call of its own.
        const t = made({ users: { supervisor: "alice", shop: "bob" }, rows: { "alice at supervisor": KEPT, "bob at shop": "shop-token" }, node });
        await t.supervisor.arrivedAs(SHOP, "carol");
        expect({ own: t.under(), gaveUp: t.gaveUp, rows: t.world.rows, called: t.called, vault: vault.asked }).toEqual({
            own: [`Bearer ${KEPT}`, undefined],
            gaveUp: [["supervisor", KEPT]],
            rows: { "bob at shop": "shop-token" },
            // ON THE FAILURE: `adopt-vault-account-for` was not called, and the vault's frame was asked nothing.
            called: [],
            vault: [],
        });
    });
});
