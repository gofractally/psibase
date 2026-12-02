// @vitest-environment node
// A page whose app's plugin could not be HAD (host.ts `attach`, `renewed`):
// "the node refused the token" is not "the app has no client plugin".
import { describe, expect, it } from "vitest";

import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";

const turns = () => new Promise((r) => setTimeout(r, 5));
const made = (answers: ("refused" | "none")[]) => {
    let loads = 0;
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        loadPlugin: async () => {
            const answer = answers[Math.min(loads++, answers.length - 1)];
            if (answer === "refused") throw new Error("not-signed-in: the network no longer takes this sign-in");
            return undefined;
        },
        subscribed: { get: async () => false, set: async () => undefined },
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    // (No broker in this test: nothing gets as far as starting a plugin.)
    (host as unknown as { start(): Promise<void> }).start = () => Promise.resolve();
    const page = (app: string) => {
        const said: Payload[] = [];
        const channel: Channel = { app, send: (payload) => void said.push(payload) };
        const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
        return { channel, states };
    };
    return { host, page, loads: () => loads };
};

describe("a page whose app's client plugin could not be had", () => {
    it("because the node refused the token: told so, and served again when the token is renewed (not left stale until a reload)", async () => {
        const h = made(["refused", "none"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect(shop.states()).toEqual(["starting", "stale: not-signed-in: the network no longer takes this sign-in"]);
        expect(h.loads()).toBe(1);
        h.host.renewed();
        await turns();
        expect(h.loads()).toBe(2);
        // (Here the node then says the app has none; with a plugin there the page would be live.)
        expect(shop.states().slice(2)).toEqual(["starting", "stale: shop has no client plugin"]);
    });
    it("because the app HAS none (the node said `not there`): that is kept, and a renewed token asks nothing again", async () => {
        const h = made(["none"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect(shop.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        h.host.renewed();
        h.host.attach(h.page("shop").channel);
        await turns();
        expect(h.loads()).toBe(1);
    });
    it("a page that is gone is not served again", async () => {
        const h = made(["refused"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        h.host.detach(shop.channel);
        h.host.renewed();
        await turns();
        expect(h.loads()).toBe(1);
    });
});
