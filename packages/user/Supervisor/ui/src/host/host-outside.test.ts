// @vitest-environment node
// A request to a host outside the network (gofractally/psibase#2456): what
// the host does with the host call `outside` (host.ts), what the request is
// as it is sent (outside.ts), the user's list (outside-store.ts), and the
// way from a host in the worker to the frame that has it made (remote.ts).
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, toHex } from "./host";
import { OUTSIDE_CAP, OUTSIDE_TIMEOUT_MS, type OutsideRequest, type OutsideResponse, allowanceText, fetchOutside, hostFault, outsideIfAllowed, requestFault } from "./outside";
import type { OutsideFor } from "./outside-client";
import { memoryOutside } from "./outside-store";
import { type FromHost, type Port, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
const bytes = (text: string) => new TextEncoder().encode(text);

const made = (user = "alice") => {
    const outsideStore = memoryOutside();
    const sent: { request: OutsideRequest; page: Channel; via: string }[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        outsideStore,
        outside: async (request: OutsideRequest, page: Channel, via: string): Promise<OutsideResponse> => {
            sent.push({ request, page, via });
            return { status: 200, contentType: "application/json", body: bytes('{"proof":1}') };
        },
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
    };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    /** A page of `app`, attached, whose own call `root` is open. */
    const page = (app: string, root: number) => {
        const channel: Channel = channelOf({ app, send: () => undefined });
        inner.channels.add(channel);
        inner.open.set(root, { channel, id: 1 });
        return channel;
    };
    let last = 100;
    const ask = (from: { app: string; origin: string; root: number }, host: string, request: object = { method: "GET", path: "/proof?block=7", content_type: "", body: "" }) => {
        const id = ++last;
        inner.hostCall({ id, from: from.app, own: from.origin === from.app && from.root !== 0, notification: false, method: "outside", json: JSON.stringify({ host, request }), ...from });
        return id;
    };
    const answerTo = async (id: number) => {
        await turns();
        return answers.find((a) => a.id === id);
    };
    return { inner, outsideStore, sent, page, ask, answerTo };
};

const H = "chain-a.example";

describe("the host call `outside`", () => {
    it("is refused with a kind of its own for a host that is not on the user's list: it names the app, the plugin and the host, and nothing is sent", async () => {
        const h = made();
        h.page("bridge", 7);
        const own = await h.answerTo(h.ask({ app: "bridge", origin: "bridge", root: 7 }, H));
        expect(own?.method).toBe("error");
        expect(JSON.parse(own!.json)).toMatch(/^not-allowed: bridge may not contact chain-a\.example: it is not on your list of outside hosts\. It can send that host anything it knows about you here\. The outside host learns which network you came from \(the Origin header\)\.$/);
        const through = await h.answerTo(h.ask({ app: "relay", origin: "bridge", root: 7 }, H));
        expect(JSON.parse(through!.json)).toMatch(/^not-allowed: bridge, through relay, may not contact chain-a\.example: /);
        expect(h.sent).toEqual([]);
        // Refused again the next time: nothing was remembered by being asked for.
        expect((await h.answerTo(h.ask({ app: "bridge", origin: "bridge", root: 7 }, H)))?.method).toBe("error");
        expect(await h.outsideStore.list("c0ffee", "alice")).toEqual([]);
    });

    it("is made for a host on the list: the request as the plugin gave it, for the page that asked, and the answer is status, content type and bytes", async () => {
        const h = made();
        const page = h.page("bridge", 7);
        await h.outsideStore.set("c0ffee", "alice", "bridge", "bridge", H, true);
        const id = h.ask({ app: "bridge", origin: "bridge", root: 7 }, H, { method: "POST", path: "/proofs", content_type: "application/octet-stream", body: toHex(Uint8Array.of(1, 2, 3)) });
        const answer = await h.answerTo(id);
        expect(answer?.method).toBe("ok");
        expect(JSON.parse(answer!.json)).toEqual({ status: 200, content_type: "application/json", body: toHex(bytes('{"proof":1}')) });
        expect(h.sent).toHaveLength(1);
        expect(h.sent[0].page).toBe(page);
        expect(h.sent[0].via).toBe("bridge");
        expect(h.sent[0].request).toEqual({ host: H, method: "POST", path: "/proofs", contentType: "application/octet-stream", body: Uint8Array.of(1, 2, 3) });
    });

    it("another app's allowance does not apply, nor the page's own for another app's plugin, nor another user's, nor another host's", async () => {
        const h = made();
        h.page("bridge", 7);
        h.page("shop", 8);
        await h.outsideStore.set("c0ffee", "alice", "bridge", "bridge", H, true);
        // shop's page; shop's plugin.
        expect(JSON.parse((await h.answerTo(h.ask({ app: "shop", origin: "shop", root: 8 }, H)))!.json)).toMatch(/^not-allowed: shop may not contact/);
        // bridge's page, relay's plugin: bridge's own allowance is not relay's.
        expect(JSON.parse((await h.answerTo(h.ask({ app: "relay", origin: "bridge", root: 7 }, H)))!.json)).toMatch(/^not-allowed: bridge, through relay, may not contact/);
        // shop's page, bridge's plugin: what was allowed in bridge's page is not allowed in shop's.
        expect(JSON.parse((await h.answerTo(h.ask({ app: "bridge", origin: "shop", root: 8 }, H)))!.json)).toMatch(/^not-allowed: shop, through bridge, may not contact/);
        // Exactly the host: not a subdomain, not the parent, not with a port.
        for (const other of ["api.chain-a.example", "a.example", "chain-a.example:8443"])
            expect(JSON.parse((await h.answerTo(h.ask({ app: "bridge", origin: "bridge", root: 7 }, other)))!.json), other).toMatch(/^not-allowed: /);
        expect(h.sent).toEqual([]);
        // Another user of this browser.
        const bob = made("bob");
        bob.page("bridge", 7);
        await bob.outsideStore.set("c0ffee", "alice", "bridge", "bridge", H, true);
        expect((await bob.answerTo(bob.ask({ app: "bridge", origin: "bridge", root: 7 }, H)))?.method).toBe("error");
        // And the pairing, once allowed, is.
        await h.outsideStore.set("c0ffee", "alice", "bridge", "relay", H, true);
        expect((await h.answerTo(h.ask({ app: "relay", origin: "bridge", root: 7 }, H)))?.method).toBe("ok");
        expect(h.sent.map((s) => s.via)).toEqual(["relay"]);
    });

    it("is refused where no page's call is at the root (a subscription's update, a timer, an event), where that call is closed, and where the page is not of the app named", async () => {
        const h = made();
        h.page("bridge", 7);
        await h.outsideStore.set("c0ffee", "alice", "bridge", "bridge", H, true);
        const none = await h.answerTo(h.ask({ app: "bridge", origin: "bridge", root: 0 }, H));
        expect(JSON.parse(none!.json)).toMatch(/^host: an outside host is contacted only for what a page asked: no page asked/);
        const closed = await h.answerTo(h.ask({ app: "bridge", origin: "bridge", root: 9 }, H));
        expect(JSON.parse(closed!.json)).toMatch(/no longer open/);
        const other = await h.answerTo(h.ask({ app: "bridge", origin: "shop", root: 7 }, H));
        expect(JSON.parse(other!.json)).toMatch(/a page of bridge asked/);
        expect(h.sent).toEqual([]);
    });

    it("is refused for what is not a request to a named https host: before the list is read", async () => {
        const h = made();
        h.page("bridge", 7);
        const from = { app: "bridge", origin: "bridge", root: 7 };
        for (const host of ["", "localhost", "10.0.0.1", "Chain-A.example", "chain-a.example/path", "user@chain-a.example", "http://chain-a.example", "chain-a.example:0", "chain-a.example:99999", "*.example", "a..example"])
            expect(JSON.parse((await h.answerTo(h.ask(from, host)))!.json), host).toMatch(/^host: /);
        await h.outsideStore.set("c0ffee", "alice", "bridge", "bridge", H, true);
        for (const request of [
            { method: "PUT", path: "/", content_type: "", body: "" },
            { method: "GET", path: "proof", content_type: "", body: "" },
            { method: "GET", path: "/a#b", content_type: "", body: "" },
            { method: "GET", path: "/a b", content_type: "", body: "" },
            { method: "GET", path: "/", content_type: "", body: "00" },
            { method: "POST", path: "/", content_type: "a\nb", body: "00" },
        ])
            expect(JSON.parse((await h.answerTo(h.ask(from, H, request)))!.json), JSON.stringify(request)).toMatch(/^host: /);
        expect(h.sent).toEqual([]);
    });

    it("nobody signed in: refused", async () => {
        const h = made("");
        h.page("bridge", 7);
        expect(JSON.parse((await h.answerTo(h.ask({ app: "bridge", origin: "bridge", root: 7 }, H)))!.json)).toMatch(/^not-signed-in: /);
    });
});

describe("the request as it is sent", () => {
    const env = (answer: (url: string, init: RequestInit) => Response | Promise<Response>) => {
        const seen: { url: string; init: RequestInit }[] = [];
        const timers: { run(): void; ms: number }[] = [];
        return {
            seen,
            timers,
            env: {
                fetch: (async (url: string, init: RequestInit) => (seen.push({ url, init }), answer(url, init))) as unknown as typeof fetch,
                setTimeout: (run: () => void, ms: number) => timers.push({ run, ms }),
                clearTimeout: () => undefined,
            },
        };
    };
    const get: OutsideRequest = { host: H, method: "GET", path: "/proof?block=7", contentType: "", body: new Uint8Array() };

    it("carries no cookie, no Authorization, no header of this network and no referrer; a redirect is not followed", async () => {
        const e = env(() => new Response("ok", { status: 200, headers: { "Content-Type": "text/plain" } }));
        const answer = await fetchOutside(get, e.env);
        expect(answer).toEqual({ status: 200, contentType: "text/plain", body: bytes("ok") });
        expect(e.seen[0].url).toBe("https://chain-a.example/proof?block=7");
        const { signal, ...init } = e.seen[0].init;
        expect(signal).toBeInstanceOf(AbortSignal);
        expect(init).toEqual({ method: "GET", headers: {}, mode: "cors", credentials: "omit", redirect: "manual", referrerPolicy: "no-referrer", cache: "no-store" });
        // A POST: its content type is the one header.
        const post = await fetchOutside({ host: "chain-a.example:8443", method: "POST", path: "/p", contentType: "application/octet-stream", body: Uint8Array.of(9) }, e.env);
        expect(post.status).toBe(200);
        expect(e.seen[1].url).toBe("https://chain-a.example:8443/p");
        expect(e.seen[1].init.headers).toEqual({ "Content-Type": "application/octet-stream" });
        expect(e.seen[1].init.body).toEqual(Uint8Array.of(9));
        expect(e.seen[1].init.credentials).toBe("omit");
        // A status the outside host gives is an answer, not a failure.
        const missing = env(() => new Response("no", { status: 404 }));
        expect((await fetchOutside(get, missing.env)).status).toBe(404);
    });

    it("a redirect is a refusal, with no location", async () => {
        // What a browser gives for `redirect: "manual"`.
        const opaque = env(() => ({ type: "opaqueredirect", status: 0, headers: new Headers(), body: null }) as unknown as Response);
        await expect(fetchOutside(get, opaque.env)).rejects.toThrow(/^host: chain-a\.example redirected: a redirect is not followed$/);
        // What another runtime gives: the 3xx itself.
        const plain = env(() => new Response(null, { status: 302, headers: { Location: "https://elsewhere.example/" } }));
        await expect(fetchOutside(get, plain.env)).rejects.toThrow(/redirected/);
        expect(plain.seen).toHaveLength(1);
    });

    it("an answer over the cap is refused, not cut: by its stated length, and by what actually arrives", async () => {
        const stated = env(() => new Response("x", { status: 200, headers: { "Content-Length": String(OUTSIDE_CAP + 1) } }));
        await expect(fetchOutside(get, stated.env)).rejects.toThrow(/^host: chain-a\.example answered more than 1048576 bytes$/);
        const streamed = env(
            () =>
                new Response(
                    new ReadableStream<Uint8Array>({
                        start(controller) {
                            for (let i = 0; i < 5; ++i) controller.enqueue(new Uint8Array(OUTSIDE_CAP / 4));
                            controller.close();
                        },
                    }),
                ),
        );
        await expect(fetchOutside(get, streamed.env)).rejects.toThrow(/answered more than/);
        // Exactly the cap is an answer.
        const full = env(() => new Response(new Uint8Array(OUTSIDE_CAP)));
        expect((await fetchOutside(get, full.env)).body.length).toBe(OUTSIDE_CAP);
    });

    it("has a time, and a host that cannot be reached is said as that", async () => {
        const slow = env((_url, init) => new Promise<Response>((_resolve, reject) => init.signal!.addEventListener("abort", () => reject(new Error("aborted")))));
        const waiting = fetchOutside(get, slow.env);
        await turns();
        expect(slow.timers.map((t) => t.ms)).toEqual([OUTSIDE_TIMEOUT_MS]);
        slow.timers[0].run();
        await expect(waiting).rejects.toThrow(/^host: chain-a\.example did not answer in 20 seconds$/);
        const down = env(() => Promise.reject(new TypeError("Failed to fetch")));
        await expect(fetchOutside(get, down.env)).rejects.toThrow(/^host: chain-a\.example could not be reached, or does not let this network read its answer$/);
    });

    it("the page that makes the request reads the list itself: handed a host that is not on it, it sends nothing", async () => {
        const store = memoryOutside();
        const e = env(() => new Response("ok"));
        const who = { chain: "c0ffee", user: "alice", app: "bridge", via: "relay" };
        await expect(outsideIfAllowed(who, get, store.has, e.env)).rejects.toThrow(/^not-allowed: bridge, through relay, may not contact chain-a\.example/);
        await store.set("c0ffee", "alice", "bridge", "bridge", H, true);
        await expect(outsideIfAllowed(who, get, store.has, e.env)).rejects.toThrow(/^not-allowed: /);
        await expect(outsideIfAllowed({ ...who, user: "" }, get, store.has, e.env)).rejects.toThrow(/^not-allowed: /);
        expect(e.seen).toEqual([]);
        await store.set("c0ffee", "alice", "bridge", "relay", H, true);
        expect((await outsideIfAllowed(who, get, store.has, e.env)).status).toBe(200);
        expect(e.seen).toHaveLength(1);
    });
});

describe("a host's name, and the list", () => {
    it("a host is a domain name in lower case with an optional port; a request names exactly it", () => {
        for (const ok of ["chain-a.example", "a.b.c.example", "chain-a.example:8443", "xn--bcher-kva.example", "outside.lvh.me:9443"]) expect(hostFault(ok), ok).toBeUndefined();
        for (const bad of ["example", "1.2.3.4", "a.example.", "-a.example", "a_b.example", "A.example", "a.example:", "a.example:08", "[::1]", " a.example"]) expect(hostFault(bad), bad).toBeDefined();
        const r = (path: string): OutsideRequest => ({ host: H, method: "GET", path, contentType: "", body: new Uint8Array() });
        expect(requestFault(r("/a?b=c&d=%20"))).toBeUndefined();
        for (const path of ["", "a", "/a#b", "/a\\b", "/a\tb", "/é"]) expect(requestFault(r(path)), path).toBeDefined();
        expect(allowanceText("bridge", "bridge", H)).toBe("bridge may contact chain-a.example");
        expect(allowanceText("bridge", "relay", H)).toBe("bridge, through relay, may contact chain-a.example");
    });

    it("the list: added once, listed in order for one user of one network, removed; what is not an app or a host is refused", async () => {
        const store = memoryOutside();
        await store.set("c0ffee", "alice", "bridge", "relay", H, true);
        await store.set("c0ffee", "alice", "bridge", "bridge", "b.example", true);
        await store.set("c0ffee", "alice", "bridge", "bridge", "a.example", true);
        await store.set("c0ffee", "alice", "bridge", "bridge", "a.example", true);
        await store.set("c0ffee", "bob", "bridge", "bridge", "bob.example", true);
        await store.set("beef", "alice", "bridge", "bridge", "other-chain.example", true);
        expect((await store.list("c0ffee", "alice")).map(({ app, via, host }) => [app, via, host])).toEqual([
            ["bridge", "bridge", "a.example"],
            ["bridge", "bridge", "b.example"],
            ["bridge", "relay", H],
        ]);
        expect((await store.list("c0ffee", "alice")).every((row) => row.at > 0)).toBe(true);
        await store.set("c0ffee", "alice", "bridge", "bridge", "a.example", false);
        await store.set("c0ffee", "alice", "bridge", "bridge", "a.example", false);
        expect(await store.has("c0ffee", "alice", "bridge", "bridge", "a.example")).toBe(false);
        expect(await store.has("c0ffee", "alice", "bridge", "relay", H)).toBe(true);
        await expect(store.set("c0ffee", "alice", "Bridge", "bridge", H, true)).rejects.toThrow(/is not an app/);
        await expect(store.set("c0ffee", "alice", "bridge", "bridge", "*.example", true)).rejects.toThrow(/domain name/);
    });
});

describe("from a host in the worker to the page that makes the request", () => {
    it("the frame that has the page that asked is handed the request, with the page's app as the frame knows it; no other frame is, and a page that is gone gets none", async () => {
        let services!: { outside(request: OutsideRequest, channel: Channel, via: string): Promise<OutsideResponse> };
        const attached: Channel[] = [];
        const connect = serveHost(
            async (_hello, s) => {
                services = s;
                return { attach: (c: Channel) => void attached.push(c), detach: () => undefined, notBelow: () => undefined, end: async () => undefined } as unknown as ClientHost;
            },
            () => undefined,
        );
        const frame = (user: string) => {
            const ports = memoryPorts();
            connect(ports.host as Port<ToHost, FromHost>);
            const asked: { request: OutsideRequest; who: OutsideFor }[] = [];
            const host = remoteHost(
                ports.frame,
                { t: "hello", user, token: "t", chain: "c0ffee", siblingTemplate: "https://{app}.net/", lock: "" },
                async () => ({}),
                async () => "t",
                () => undefined,
                async (request, who) => (asked.push({ request, who }), { status: 200, contentType: "text/plain", body: bytes(who.app) }),
            );
            return { host, asked };
        };
        const a = frame("alice");
        const b = frame("alice");
        a.host.attach(channelOf({ app: "bridge", send: () => undefined }));
        b.host.attach(channelOf({ app: "shop", send: () => undefined }));
        await turns();
        expect(attached.map((c) => c.app)).toEqual(["bridge", "shop"]);
        const request: OutsideRequest = { host: H, method: "POST", path: "/p", contentType: "application/octet-stream", body: Uint8Array.of(1, 2) };
        const answer = await services.outside(request, attached[0], "relay");
        expect(answer).toEqual({ status: 200, contentType: "text/plain", body: bytes("bridge") });
        expect(a.asked).toEqual([{ request, who: { chain: "c0ffee", user: "alice", app: "bridge", via: "relay" } }]);
        expect(b.asked).toEqual([]);
        // A page no frame has: nobody makes the request.
        await expect(services.outside(request, channelOf({ app: "bridge", send: () => undefined }), "bridge")).rejects.toThrow(/^host: the page that asked for this is gone$/);
        // A frame that was given no door makes none.
        const ports = memoryPorts();
        connect(ports.host as Port<ToHost, FromHost>);
        const plain = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c0ffee", siblingTemplate: "", lock: "" }, async () => ({}), async () => "t", () => undefined);
        plain.attach(channelOf({ app: "tokens", send: () => undefined }));
        await turns();
        await expect(services.outside(request, attached[2], "tokens")).rejects.toThrow(/^host: this client makes no outside requests$/);
    });
});
