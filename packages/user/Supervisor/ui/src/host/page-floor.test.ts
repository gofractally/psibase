// A PAGE'S READS ARE NOT OLDER THAN THE EVENT IT WAS TOLD (common-lib read-floor.ts). The node sends an event when
// its transaction is applied and answers a query from the head, which has it a block later: a page that reads again
// because of the event must get the new state on its FIRST read, and writes no loop for it. Here: the handler is
// given the event's block; the page's floor rises to it; a query the page fetches says it and is asked again while
// the node is a little behind; a call into a plugin of the older kind says it; and what the older kind's host
// remembers of an earlier block does not answer it.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_AGAIN, AT_LEAST_BLOCK, BLOCK_STAMP, WAITED } from "./floor";
import { entryFloor, keptServes } from "./read-at-least";

const lib = async () => {
    // A page has one floor: each test is a page of its own.
    vi.resetModules();
    return import("@psibase/common-lib");
};
const floorOf = async () => import("../../../../CommonApi/common/packages/common-lib/src/read-floor");

/** A request's headers, by lower-case name. */
const headersOf = (given: HeadersInit | undefined): Record<string, string> => {
    const out: Record<string, string> = {};
    const all = given && typeof (given as Headers).forEach === "function" && !Array.isArray(given) ? (given as Headers) : new Headers(given);
    all.forEach((value, key) => void (out[key.toLowerCase()] = value));
    return out;
};
/** A node that answers as of the blocks given, one after another (the last one again after that), and keeps what it was asked. */
const node = (stamps: (number | undefined)[], waited = false) => {
    const asked: Record<string, string>[] = [];
    const ask = async (init: RequestInit) => {
        asked.push(headersOf(init.headers));
        const stamp = stamps[Math.min(asked.length - 1, stamps.length - 1)];
        return new Response(`as of ${stamp}`, { headers: { ...(stamp ? { [BLOCK_STAMP]: String(stamp) } : {}), ...(waited ? { [WAITED]: "900" } : {}) } });
    };
    return { asked, ask };
};
const header = AT_LEAST_BLOCK.toLowerCase();

describe("a page's own query (read-floor.ts `fetchAtLeast`)", () => {
    it("with no floor is made once, exactly as it was given", async () => {
        await lib();
        const { fetchAtLeast } = await floorOf();
        const n = node([50]);
        const init = { method: "POST", body: "{ q }" };
        const seen: RequestInit[] = [];
        await fetchAtLeast((i) => (seen.push(i), n.ask(i)), init);
        expect(seen).toEqual([init]);
        expect(seen[0]).toBe(init);
    });
    it("SAYS THE FLOOR TO THE NODE, and an answer of the block before is not the one the page gets: it is asked again until the node is there", async () => {
        await lib();
        const { fetchAtLeast, raiseReadFloor } = await floorOf();
        raiseReadFloor(2591);
        const n = node([2590, 2590, 2591]);
        const pauses: number[] = [];
        const answer = await fetchAtLeast(n.ask, { method: "POST", body: "{ q }", headers: { "Content-Type": "application/graphql" } }, async (ms) => void pauses.push(ms));
        expect(await answer.text()).toBe("as of 2591");
        expect(n.asked.map((h) => h[header])).toEqual(["2591", "2591", "2591"]);
        expect(n.asked[0]["content-type"]).toBe("application/graphql");
        expect(pauses).toEqual([ASK_AGAIN.ms, ASK_AGAIN.ms]);
    });
    it("is bounded: a node that stays behind is asked a few times more, its answer is then used, and the next read does not wait again", async () => {
        await lib();
        const { fetchAtLeast, raiseReadFloor, readFloor } = await floorOf();
        raiseReadFloor(2591);
        const n = node([2590]);
        const answer = await fetchAtLeast(n.ask, { method: "POST" }, async () => undefined);
        expect(await answer.text()).toBe("as of 2590");
        expect(n.asked.length).toBe(1 + ASK_AGAIN.times);
        expect(readFloor()).toBe(2590);
        // (Where the node itself waited, its wait was the pause: once more, at once.)
        raiseReadFloor(2600);
        const parked = node([2599], true);
        await fetchAtLeast(parked.ask, { method: "POST" }, async () => undefined);
        expect(parked.asked.length).toBe(1 + ASK_AGAIN.afterWait);
    });
    it("an answer far below (the chain the page knew is gone) is used and the floor is dropped; one that says no block is used", async () => {
        await lib();
        const { fetchAtLeast, raiseReadFloor, readFloor } = await floorOf();
        raiseReadFloor(2591);
        const none = node([undefined]);
        await fetchAtLeast(none.ask, { method: "POST" });
        expect(none.asked.length).toBe(1);
        expect(readFloor()).toBe(2591);
        const far = node([12]);
        await fetchAtLeast(far.ask, { method: "POST" });
        expect(far.asked.length).toBe(1);
        expect(readFloor()).toBe(0);
    });
    it("a block the caller names itself counts where it is higher, and `atLeast()` is the header for a request made by other means", async () => {
        await lib();
        const { fetchAtLeast, raiseReadFloor, atLeast } = await floorOf();
        expect(atLeast()).toEqual({});
        expect(atLeast(7)).toEqual({ [AT_LEAST_BLOCK]: "7" });
        raiseReadFloor(40);
        raiseReadFloor("41");
        raiseReadFloor(-1);
        expect(atLeast()).toEqual({ [AT_LEAST_BLOCK]: "40" });
        expect(atLeast(7)).toEqual({ [AT_LEAST_BLOCK]: "40" });
        const n = node([44]);
        await fetchAtLeast(n.ask, { method: "POST", headers: atLeast(44) });
        expect(n.asked.map((h) => h[header])).toEqual(["44"]);
    });
});

describe("the page's fetch, as the library wraps it (rpc.ts)", () => {
    const native = window.fetch;
    afterEach(() => {
        window.fetch = native;
        delete (window as unknown as { __psibaseFetch?: boolean }).__psibaseFetch;
    });
    it("A QUERY THE PAGE FETCHES ITSELF SAYS THE FLOOR; anything that is no query goes out as it was", async () => {
        const sent: { url: string; headers: Record<string, string> }[] = [];
        window.fetch = (async (url: string, init?: RequestInit) => {
            sent.push({ url: String(url), headers: headersOf(init?.headers) });
            return new Response("{}", { headers: { [BLOCK_STAMP]: "2591" } });
        }) as typeof window.fetch;
        delete (window as unknown as { __psibaseFetch?: boolean }).__psibaseFetch;
        const { raiseReadFloor } = await lib();
        await window.fetch("/graphql", { method: "POST", body: "{ before }" });
        raiseReadFloor(2591);
        await window.fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ record }" });
        await window.fetch("/pql", { method: "POST", body: new Uint8Array([1, 2]) });
        await window.fetch("/common/tapos/head");
        await window.fetch("/push_transaction", { method: "POST", body: "x" });
        expect(sent.map((s) => [new URL(s.url, "https://x.invalid").pathname, s.headers[header]])).toEqual([
            ["/graphql", undefined],
            ["/graphql", "2591"],
            ["/pql", "2591"],
            ["/common/tapos/head", undefined],
            ["/push_transaction", undefined],
        ]);
    });
});

describe("an event of the app's plugin, told to the page (client-plugin.ts)", () => {
    afterEach(() => document.getElementById("iframe-client-host")?.remove());

    it("THE HANDLER IS GIVEN THE BLOCK THE HOST SAYS THE EVENT IS OF, the floor is there BEFORE the handler runs, and a call into a plugin of the older kind says it", async () => {
        const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, buildClientPluginMessage, buildFunctionCallRequest, clientPlugin, readFloor } = await lib();
        document.getElementById("iframe-client-host")?.remove();
        const posted: any[] = [];
        const frame = { postMessage: (message: unknown) => void posted.push(message) };
        const create = document.createElement.bind(document);
        const spy = vi.spyOn(document, "createElement").mockImplementation(((tag: string, options?: ElementCreationOptions) => {
            if (tag !== "iframe") return create(tag, options);
            const element = create("div");
            let src = "";
            Object.defineProperty(element, "src", { get: () => src, set: (v: string) => (src = v) });
            Object.defineProperty(element, "contentWindow", { get: () => frame });
            return element;
        }) as typeof document.createElement);
        const plugin = clientPlugin();
        spy.mockRestore();
        const origin = new URL((document.getElementById("iframe-client-host") as HTMLIFrameElement).src).origin;
        const say = (data: unknown) => window.dispatchEvent(new MessageEvent("message", { data, origin, source: frame as unknown as Window }));
        say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: ["session", "network-name"] });
        for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
        const channel = posted[0].channel as string;
        say(buildClientPluginMessage(channel, { kind: "state", state: { status: "live", reason: "", user: "alice", service: "union-vote", session: 5 } }));

        const heard: unknown[] = [];
        plugin.on("roles_members_changed", (args: unknown, of: { block?: number }) => heard.push([args, of, readFloor()]));
        expect(buildFunctionCallRequest({ service: "union-vote", method: "record", params: [] }).atLeast).toBeUndefined();
        say(buildClientPluginMessage(channel, { kind: "event", session: 5, name: "roles_members_changed", json: '{"account":"larimerllc"}', block: 2591 }));
        expect(heard).toEqual([[{ account: "larimerllc" }, { block: 2591 }, 2591]]);
        expect(buildFunctionCallRequest({ service: "union-vote", method: "record", params: [] }).atLeast).toBe(2591);
        // (A host that says no block: the handler is told so, and nothing is raised.)
        say(buildClientPluginMessage(channel, { kind: "event", session: 5, name: "roles_members_changed", json: "{}" }));
        expect(heard[1]).toEqual([{}, {}, 2591]);
    });
});

describe("a call into a plugin of the older kind that says the page's floor (supervisor.ts `entry`, plugin-host.ts)", () => {
    it("the floor is taken only as a block number", () => {
        expect(entryFloor(2591)).toBe(2591);
        for (const not of [undefined, null, "2591", 0, -3, 1.5, 2 ** 40, {}]) expect(entryFloor(not)).toBeUndefined();
    });
    it("WHAT IS REMEMBERED OF AN EARLIER BLOCK DOES NOT ANSWER IT; what is of the floor or after does, and so does anything where no floor is said", () => {
        expect(keptServes(2591, 2590)).toBe(false);
        expect(keptServes(2591, 0)).toBe(false);
        expect(keptServes(2591, 2591)).toBe(true);
        expect(keptServes(2591, 2600)).toBe(true);
        expect(keptServes(undefined, 2590)).toBe(true);
        expect(keptServes(undefined, 0)).toBe(true);
    });
});
