// @vitest-environment node
// A page whose app's plugin could not be HAD (host.ts `attach`, `renewed`):
// "the node refused the token" is not "the app has no client plugin".
import { describe, expect, it } from "vitest";

import { type Channel, ClientHost, type HostDeps, type Payload, TOKEN_ASKED_MS } from "./host";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
const made = (answers: ("refused" | "broken" | "none")[]) => {
    let loads = 0;
    const timers: { run: () => void; ms: number }[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        loadPlugin: async () => {
            const answer = answers[Math.min(loads++, answers.length - 1)];
            if (answer === "refused") throw new Error("not-signed-in: the network no longer takes this sign-in");
            if (answer === "broken") throw new Error("Out of memory");
            return undefined;
        },
        subscribed: { get: async () => false, set: async () => undefined },
        now: () => 0,
        setTimeout: (run: () => void, ms: number) => void timers.push({ run, ms }),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    // (No broker in this test: nothing gets as far as starting a plugin.)
    (host as unknown as { start(): Promise<void> }).start = () => Promise.resolve();
    const page = (app: string) => {
        const said: Payload[] = [];
        const channel: Channel = channelOf({ app, send: (payload) => void said.push(payload) });
        const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
        return { channel, states };
    };
    return { host, page, loads: () => loads, timers };
};

describe("a page whose app's client plugin could not be had", () => {
    it("because the node refused the token: the page stays `starting` while the frames are asked for the token, and is served again when it is renewed; it is never told `stale` for a sign-in that was only renewed", async () => {
        const h = made(["refused", "none"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        // (Nothing is told of the refusal yet: the frames have been asked for the token.)
        expect(shop.states()).toEqual(["starting"]);
        expect(h.timers.map((t) => t.ms)).toEqual([TOKEN_ASKED_MS]);
        expect(h.loads()).toBe(1);
        h.host.renewed();
        await turns();
        expect(h.loads()).toBe(2);
        // (Here the node then says the app has none; with a plugin there the page would be live.)
        expect(shop.states().slice(1)).toEqual(["starting", "stale: shop has no client plugin"]);
        // What the first serving would have said, had nothing followed, is not said after the second began.
        h.timers[0].run();
        expect(shop.states().length).toBe(3);
    });
    it("because the node refused the token, and the socket's making again throws when the token is renewed (whoever is told that a subscription ended threw): the page is served again all the same, and the throw comes up", async () => {
        const h = made(["refused", "none"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        // (The host of `made` has no socket: this one's making again throws, as a socket's does where whoever it tells throws.)
        (h.host as unknown as { socket: unknown }).socket = {
            reconnect: () => {
                throw new Error("the plugin's module trapped");
            },
        };
        expect(() => h.host.renewed()).toThrow("the plugin's module trapped");
        await turns();
        expect([h.loads(), shop.states()]).toEqual([2, ["starting", "starting", "stale: shop has no client plugin"]]);
    });
    it("because the node refused the token and NOTHING followed (no token renewed, the session not ended): the page is told of the refusal then, not left `starting` for ever", async () => {
        const h = made(["refused"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect(shop.states()).toEqual(["starting"]);
        h.timers[0].run();
        expect(shop.states()).toEqual(["starting", "stale: not-signed-in: the network no longer takes this sign-in"]);
    });
    it("because the node refused the token and the session ENDED: the host tells the page nothing more (whoever ended it tells every page to sign in again)", async () => {
        const h = made(["refused"]);
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        h.host.end();
        h.timers[0].run();
        expect(shop.states()).toEqual(["starting"]);
    });
    it("because it could not be STARTED, once: the page is told why; when the page asks again (a live query) and the start then comes to something, the page is told that, not left with the old reason", async () => {
        const h = made(["broken", "none"]);
        const shop = h.page("shop");
        const other = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect(shop.states()).toEqual(["starting", "stale: Out of memory"]);
        // The person presses "Try again": the page opens its live query anew, which has the plugin started.
        h.host.live(shop.channel, 1, new Uint8Array([1]));
        await turns();
        expect(h.loads()).toBe(2);
        // (Here the node then says the app has none; with a plugin there the page would be live.)
        expect(shop.states().slice(2)).toEqual(["starting", "stale: shop has no client plugin"]);
        // A page that was not told of a failed start is told nothing more by another page's asking.
        h.host.attach(other.channel);
        await turns();
        const before = other.states().length;
        h.host.live(shop.channel, 2, new Uint8Array([1]));
        await turns();
        expect(other.states().length).toBe(before);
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

// One app's plugin calls another's whose page nobody has open (the
// exchange's asks the wallet's): the broker keeps the call and asks the
// host for the plugin (`load_plugin`), and is told what came of it.
describe("a plugin that another plugin addressed and that is not started", () => {
    const asked = (h: ReturnType<typeof made>) => {
        const told: [string, boolean][] = [];
        const empty = { error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0 };
        (h.host as unknown as { broker: unknown }).broker = { pluginLoaded: (app: string, added: boolean) => (told.push([app, added]), empty) };
        const call = (from: string, app: string, notification: boolean) =>
            (h.host as unknown as { hostCall(call: unknown): void }).hostCall({ id: notification ? 0 : 7, from, app, origin: app, root: 0, method: "load_plugin", json: JSON.stringify({ app: "tokens" }), notification });
        return { told, call };
    };
    it("is asked for at the app's own site, as for a page of the app, and the broker is told what came of it", async () => {
        const h = made(["none"]);
        const { told, call } = asked(h);
        call("host", "tokens", true);
        await turns();
        expect(h.loads()).toBe(1);
        expect(told).toEqual([["tokens", false]]);
        // Could not be asked (the node refused the token): said as not added, and asked again the next time.
        const again = made(["refused", "none"]);
        const second = asked(again);
        second.call("host", "tokens", true);
        await turns();
        second.call("host", "tokens", true);
        await turns();
        expect(again.loads()).toBe(2);
        expect(second.told).toEqual([["tokens", false], ["tokens", false]]);
    });
    it("only on the BROKER's own word: a plugin's host call of that name loads nothing, whatever name it carries", async () => {
        const h = made(["none"]);
        const { told, call } = asked(h);
        const failed: string[] = [];
        (h.host as unknown as { fail(id: number, text: string): void }).fail = (_id, text) => void failed.push(text);
        call("exchange", "exchange", true);
        call("exchange", "exchange", false);
        await turns();
        expect(h.loads()).toBe(0);
        expect(told).toEqual([]);
        expect(failed).toEqual(["host: load_plugin: only the broker asks for a plugin"]);
    });
    it("a name that is not an account's is not fetched", async () => {
        const h = made(["none"]);
        const { told, call } = asked(h);
        call("host", "x-admin", true);
        call("host", "tokens/view", true);
        await turns();
        expect(h.loads()).toBe(0);
        expect(told).toEqual([["x-admin", false], ["tokens/view", false]]);
    });
});
