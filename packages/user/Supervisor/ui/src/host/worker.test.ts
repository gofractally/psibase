// @vitest-environment node
// WHAT THE HOST'S WORKER GIVES THE SHARED HOST FOR THE CHECK OF ITS TOKEN (./worker.ts, the fourth it hands
// `serveHost`). What the shared host DOES with that check is held in ./remote.test.ts, which hands `serveHost` a check
// of its own. Here: that the worker gives one at all, what that one asks the node, and what each answer comes to:
// the token is still taken (true), it was given up (false), or that is NOT KNOWN (undefined), which is neither.
//
// The worker's file is loaded as it is. What it starts when it is loaded is stood in for: the broker's file is not
// fetched, and `serveHost` only keeps what it was handed.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { APP_PLACEHOLDER, type ToHost } from "./remote";

const handed = vi.hoisted(() => ({ toServeHost: [] as unknown[][] }));
vi.mock("./remote", async (original) => ({
    ...(await original<typeof import("./remote")>()),
    serveHost: (...given: unknown[]) => (handed.toServeHost.push(given), () => undefined),
}));
vi.mock("./deps", () => ({ loadBroker: async () => undefined, makeDeps: async () => ({}) }));
vi.mock("./host", () => ({ ClientHost: class {} }));

type Hello = Extract<ToHost, { t: "hello" }>;
type Check = (hello: Hello, token: string) => Promise<boolean | undefined>;
const hello: Hello = { t: "hello", user: "alice", token: undefined, chain: "c0ffee", siblingTemplate: `https://${APP_PLACEHOLDER}.example/`, lock: "lock-a" };

/** The node: every request is answered by `answer`; `asked` is each request as it left (address, who asks, cookies, cache). */
const node = (answer: () => Promise<unknown>) => {
    const asked: unknown[] = [];
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init?: { headers?: Record<string, string>; credentials?: string; cache?: string }) => {
            asked.push([url, init?.headers, init?.credentials, init?.cache]);
            return answer();
        }),
    );
    return asked;
};
const says = (status: number, body: unknown) => async () => ({
    ok: status >= 200 && status < 300,
    status,
    json: async () => {
        if (body === undefined) throw new SyntaxError("Unexpected end of JSON input");
        return body;
    },
});

/** The worker, loaded anew: what it handed `serveHost`. */
const worker = async () => {
    handed.toServeHost.length = 0;
    vi.resetModules();
    await import("./worker");
    return handed.toServeHost;
};

beforeEach(() => vi.stubGlobal("self", { location: { href: "https://supervisor.example/assets/worker.js" }, close: vi.fn() }));
afterEach(() => vi.unstubAllGlobals());

describe("the check of the host's token, as the worker gives it to the shared host", () => {
    it("IS GIVEN: the worker serves one shared host, and hands it a check (without one a frame that joins has the host's token checked by nobody)", async () => {
        const given = await worker();
        expect(given.length).toBe(1);
        expect(typeof given[0][3]).toBe("function");
    });

    it("asks the node WHOSE THE TOKEN IS: `/common/whoami` at the supervisor's own host of the frame's network, with the token ALONE (no cookie goes with it), and never from a cache", async () => {
        const check = (await worker())[0][3] as Check;
        const asked = node(says(200, { account: "alice" }));
        await check(hello, "t0k");
        expect(asked).toEqual([["https://supervisor.example/common/whoami", { Authorization: "Bearer t0k" }, "omit", "no-store"]]);
    });

    it("THE ACCOUNT THE NODE NAMES IS COMPARED WITH THE FRAME'S USER: the user's own is still taken; another account's, and nobody's, is given up", async () => {
        const check = (await worker())[0][3] as Check;
        const word = async (body: unknown) => (node(says(200, body)), check(hello, "t0k"));
        expect([await word({ account: "alice" }), await word({ account: "bob" }), await word({ account: null })]).toEqual([true, false, false]);
    });

    it("A REFUSAL OF THE REQUEST (401, 403) says the same as nobody: given up", async () => {
        const check = (await worker())[0][3] as Check;
        const word = async (status: number) => (node(says(status, { error: "sign-in required" })), check(hello, "t0k"));
        expect([await word(401), await word(403)]).toEqual([false, false]);
    });

    it("ANYTHING ELSE IS NOT KNOWN, which is not `given up`: a node that did not answer, another status (a node from before `whoami`: 404; 500), an answer that names no account, and one that is no JSON", async () => {
        const check = (await worker())[0][3] as Check;
        const word = async (answer: () => Promise<unknown>) => (node(answer), check(hello, "t0k"));
        expect([
            await word(async () => {
                throw new TypeError("Failed to fetch");
            }),
            await word(says(404, {})),
            await word(says(500, { account: "alice" })),
            await word(says(200, {})),
            await word(says(200, null)),
            await word(says(200, undefined)),
        ]).toEqual([undefined, undefined, undefined, undefined, undefined, undefined]);
    });
});
