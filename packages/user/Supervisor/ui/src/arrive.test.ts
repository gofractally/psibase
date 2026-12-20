// AN ARRIVING ACCOUNT'S SESSION COOKIE LASTS AS LONG AS ITS TOKEN (arrive.ts): asked through the frame's one door, the
// `arrive/finish` message of the app's page that holds it. The vault's frame, the node and the legacy supervisor are
// stand-ins that record; the clock is set, never waited for.
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const NETWORK = "net.example:8443";
const APP_ORIGIN = `https://shop.${NETWORK}`;
const NOW = Date.parse("2026-12-02T12:00:00Z");
const SECONDS = NOW / 1000;
const part = (text: string) => Buffer.from(text).toString("base64url");
const jwt = (claims: unknown) => `${part('{"typ":"JWT"}')}.${part(JSON.stringify(claims))}.c2ln`;

/** The vault's frame under this one: an account arrived for the app, with its sign-in; its keys are under this app's pages. */
const vault = vi.hoisted(() => ({ asked: [] as { op: string; app: string }[] }));
vi.mock("./vault-client", () => ({
    vaultRequest: async (_service: string, _account: string, request: { op: string; app: string }) => {
        vault.asked.push(request);
        if (request.op === "ks/arrived") return { ok: true, value: { account: "alice", login: part("the sign-in the vault's page signed") } };
        if (request.op === "ks/held") return { ok: true, value: { partition: false, accounts: ["alice"] } };
        return { ok: false, code: "unavailable" };
    },
}));
/** The plugins, told who the app is entered as. */
const entered = vi.hoisted(() => [] as [string, string][]);
vi.mock("./legacy-start", () => ({
    startLegacySupervisor: async () => ({ arrivedAs: async (origin: string, account: string) => void entered.push([origin, account]) }),
}));

/** The node: the session it answers the sign-in with, and every request it was sent. */
const node = { token: "", seen: [] as { url: string; init: RequestInit }[] };
/** What the node was asked to set as the app host's cookie, in order. */
const cookies = () => node.seen.filter((s) => s.url === `${APP_ORIGIN}/common/set-host-cookie`).map((s) => JSON.parse(s.init.body as string) as unknown);

/** THE APP'S PAGE: this frame's parent and the top window. What the frame told it, and who waits for which answer. */
const heard = new Map<string, (message: { type: string }) => void>();
const page = {
    postMessage: (message: { id: string; type: string }, to: string) => {
        expect(to).toBe(APP_ORIGIN);
        heard.get(message.id)?.(message);
    },
} as unknown as Window;
/** The page says `arrive/finish`; answers what the frame tells it for that message. */
const finish = (id: string) =>
    new Promise<{ type: string }>((resolve) => {
        heard.set(id, resolve);
        window.dispatchEvent(new MessageEvent("message", { data: { v: 1, id, type: "arrive/finish" }, origin: APP_ORIGIN, source: page }));
    });

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/arrive.html`);
    // (This document's origin, as a browser has it; its parent and top: the app's page, and nothing above it.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: page });
    Object.defineProperty(window, "top", { configurable: true, value: page });
    vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
        node.seen.push({ url, init });
        if (url === `https://transact.${NETWORK}/login`) return { ok: true, json: async () => ({ access_token: node.token }) };
        return { ok: url === `${APP_ORIGIN}/common/set-host-cookie` };
    });
    await import("./arrive");
});
afterAll(() => vi.unstubAllGlobals());
beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(NOW);
    window.localStorage.clear();
    node.seen.length = 0;
    vault.asked.length = 0;
    entered.length = 0;
});
afterEach(() => vi.useRealTimers());

describe("AN ARRIVING ACCOUNT'S SESSION: the app host's cookie is set for as long as the token has left", () => {
    it("the node is asked to keep the session for exactly the seconds the token has left: an hour, a minute and a half, a quarter of a year", async () => {
        for (const [id, life] of [
            ["hour", 3600],
            ["short", 90],
            ["quarter", 90 * 24 * 3600],
        ] as const) {
            node.token = jwt({ sub: "alice", exp: SECONDS + life });
            expect((await finish(id)).type, id).toBe("arrive/done");
            expect(cookies().at(-1), id).toEqual({ name: "SESSION", value: node.token, maxAge: life, httpOnly: true });
        }
        expect(cookies()).toHaveLength(3);
        // (The sign-in was exchanged at the node, and the plugins were told who the app is entered as: the round was whole.)
        expect(node.seen.map((s) => s.url).slice(0, 2)).toEqual([`https://transact.${NETWORK}/login`, `${APP_ORIGIN}/common/set-host-cookie`]);
        expect(entered).toEqual([[APP_ORIGIN, "alice"], [APP_ORIGIN, "alice"], [APP_ORIGIN, "alice"]]);
    });
    it("a session whose token does not say when it runs out is not set at all: the node is not asked, the plugins are not told, and the page hears that nothing waited", async () => {
        // (Which tokens say nothing readable: token-life.test.ts.)
        const tokens = { "no-exp": jwt({ sub: "alice" }), "exp-not-a-number": jwt({ sub: "alice", exp: null }), "not-a-token": "not-a-token" };
        for (const [id, token] of Object.entries(tokens)) {
            node.token = token;
            expect((await finish(id)).type, id).toBe("arrive/nothing");
        }
        expect(node.seen.map((s) => s.url)).toEqual(Object.keys(tokens).map(() => `https://transact.${NETWORK}/login`));
        expect(cookies()).toEqual([]);
        expect(entered).toEqual([]);
    });
});
