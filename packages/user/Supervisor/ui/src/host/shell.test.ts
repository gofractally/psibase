// @vitest-environment node
// THE NETWORK'S TERMINAL PAGE and the one allowance made for it (shell.ts):
// what it admits, and that every other origin's page is still refused, at
// each place a transaction passes on its way to the key (consent.ts), where
// a channel is made (viewOf), where a host learns of one (remote.ts), and
// for the user's own files (host.ts, FILES).
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Claims, type ConsentStores, checkHostTransaction } from "./consent";
import { type Channel, ClientHost, type HostDeps, type Payload, UNKNOWN_METHOD } from "./host";
import { type FromHost, type ToHost, memoryPorts, serveHost } from "./remote";
import { SHELL_APP, isShell, mustBeEntered, viewOf } from "./shell";
import { packTransaction } from "./transaction";

describe("which app a channel is the view of", () => {
    it("is the origin's own app when the page names none: every page, the terminal page too", () => {
        expect(viewOf("tokens", undefined)).toEqual({ app: "tokens", shell: undefined });
        expect(viewOf(SHELL_APP, undefined)).toEqual({ app: SHELL_APP, shell: SHELL_APP });
    });
    it("is the app the terminal page names", () => {
        expect(viewOf("cli", "tokens")).toEqual({ app: "tokens", shell: "cli" });
    });
    it("REFUSED: a page of ANY OTHER origin that names a view, its own app's included; nothing is opened for it", () => {
        for (const origin of ["tokens", "shop", "supervisor", "www", "vault", "cli2", "clis", "x-cli", "cli-x", ""])
            for (const named of ["tokens", origin, "cli"]) expect(viewOf(origin, named), `${origin} names ${named}`).toBeUndefined();
    });
    it("REFUSED: a name that cannot be an app's, from the terminal page too", () => {
        for (const named of ["tokens/view", "", "Tokens", "x-admin", "a--b", "abcdefghijk", 7, null, {}, ["tokens"]]) expect(viewOf("cli", named)).toBeUndefined();
    });
    it("only the one name is the mark", () => {
        expect(isShell("cli")).toBe(true);
        for (const other of ["tokens", "", "CLI", "cli ", undefined, null, true]) expect(isShell(other)).toBe(false);
    });
    // A SPIKE (gofractally/psibase#2444): the dock holds one frame for every app it shows, and names the app.
    it("the spike: the dock's page too names the app a channel is the view of, and is a mark; a channel of its own is an ordinary page's", () => {
        expect(viewOf("home", "tokens")).toEqual({ app: "tokens", shell: "home" });
        expect(viewOf("home", undefined)).toEqual({ app: "home", shell: undefined });
        expect(isShell("home")).toBe(true);
        for (const named of ["x-admin", "Tokens", "", 7, null]) expect(viewOf("home", named)).toBeUndefined();
        for (const origin of ["homes", "home2", "x-home", "www"]) expect(viewOf(origin, "tokens"), origin).toBeUndefined();
    });
});

const act = (service: string, method = "act") => ({ service, method, data: Uint8Array.of(1, 2, 3) });
const packed = (actions: ReturnType<typeof act>[], user = "alice") => packTransaction(actions.map((a) => ({ sender: user, ...a })));
const stores = (entered: Record<string, string | undefined>, asked: string[] = []): ConsentStores => ({
    enteredAs: async (app) => (asked.push(app), entered[app]),
    vouched: async () => true,
    autoFill: async () => ({ ok: false, why: "not asked here" }),
    verifiers: async () => ["verify-x"],
});
const claims = (change: Partial<Claims> = {}): Claims => ({ chain: "c0ffee", user: "alice", page: "tokens", opener: "tokens", under: undefined, fuel: 0, confirm: false, ...change });
const check = async (actions: ReturnType<typeof act>[], change: Partial<Claims>, entered: Record<string, string | undefined>, asked: string[] = []) => {
    const result = await checkHostTransaction(packed(actions), claims(change), stores(entered, asked));
    return result.ok ? result.checked.branch : result.why;
};

describe("THE CHECK for the terminal page", () => {
    it("THE DOCK: an app's page there has what its own page has, where BOTH the dock and the app itself are entered as the user: its own actions, a transaction several apps' plugins built, a standing permission, evidence; never an account-control service's action", async () => {
        const both = { home: "alice", tokens: "alice" };
        const asked: string[] = [];
        expect(await check([act("tokens", "transfer")], { shell: "home" }, both, asked)).toBe("own");
        expect(asked).toEqual(["home", "tokens"]);
        expect(await check([act("tokens")], { shell: "home" }, { tokens: "alice" })).toMatch(/^not-signed-in: home is not entered as alice/);
        // Another app's action with nobody's word: refused, as on the app's own page.
        expect(await check([act("tokens"), act("symbol")], { shell: "home" }, both)).toMatch(/an action of another service is not signed for a page of tokens unasked/);
        // JOINED: the bridge's page in the dock, the wallet's transfer allowed by the wallet's own plugin. The wallet
        // must be entered as the user ITSELF, as outside the dock: the dock's entry does not stand in for it.
        const three = { home: "alice", bridge: "alice", tokens: "alice" };
        const joined: string[] = [];
        expect(await check([act("bridge"), act("tokens", "transfer")], { shell: "home", page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "once" }] }, three, joined)).toBe("joined");
        expect(joined).toEqual(["home", "bridge", "tokens"]);
        expect(await check([act("bridge"), act("tokens", "transfer")], { shell: "home", page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "standing" }] }, three)).toBe("joined");
        expect(await check([act("bridge"), act("tokens", "transfer")], { shell: "home", page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "once" }] }, { home: "alice", bridge: "alice" })).toMatch(/^not-signed-in: tokens, whose plugin allowed its action, is not entered as alice/);
        // STANDING (the keeper of the permission is entered itself), and evidence.
        expect(await check([act("tokens", "transfer")], { shell: "home", page: "shop", opener: "tokens", under: "tokens" }, { home: "alice", shop: "alice", tokens: "alice" })).toBe("standing");
        expect(await check([act("tokens", "transfer")], { shell: "home", page: "shop", opener: "tokens", under: "tokens" }, { home: "alice", shop: "alice" })).toMatch(/^not-signed-in: tokens, which keeps the permission, is not entered as alice/);
        expect(await check([act("bridge")], { shell: "home", page: "bridge", opener: "bridge", evidence: [{ verifyService: "verify-x", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "bridge" }] }, three)).toBe("own");
        // Never an account-control service's, and the dock has no actions of its own.
        expect(await check([act("accounts", "setAuthServ")], { shell: "home", page: "accounts", opener: "accounts" }, { home: "alice", accounts: "alice" })).toMatch(/sent from its own page only, not from the dock/);
        expect(await check([act("home")], { shell: "home", page: "home", opener: "home" }, { home: "alice" })).toMatch(/has no actions of its own/);
    });
    it("THE DOCK'S ENTRY GIVES AN APP NOTHING: an app that was not entered as the dock's account (a site that serves visitors, or one entered at its own host as somebody else) has nothing signed there", async () => {
        // Never entered: the dock is alice's, the app is nobody's.
        expect(await check([act("tokens", "transfer")], { shell: "home" }, { home: "alice" })).toMatch(/^needs-entry: tokens is not opened as alice in this browser/);
        // Entered at its own host as somebody else: it acts as neither.
        expect(await check([act("tokens", "transfer")], { shell: "home" }, { home: "alice", tokens: "bob" })).toMatch(/^needs-entry: tokens is not opened as alice/);
        // A guest there ("" is a record too).
        expect(await check([act("evil")], { shell: "home", page: "evil", opener: "evil" }, { home: "alice", evil: "" })).toMatch(/^needs-entry: evil is not opened as alice/);
    });
    it("THE TERMINAL PAGE stays narrower than the dock: no joined transaction, no standing permission, no evidence", async () => {
        expect(await check([act("bridge"), act("tokens")], { shell: "cli", page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "once" }] }, { cli: "alice" })).toMatch(/not from the terminal page/);
        expect(await check([act("tokens")], { shell: "cli", page: "shop", opener: "tokens", under: "tokens" }, { cli: "alice" })).toMatch(/not used from the terminal page/);
    });
    it("signs the named app's own actions where the TERMINAL PAGE is entered as the user; the named app need not be entered", async () => {
        const asked: string[] = [];
        expect(await check([act("tokens", "transfer")], { shell: "cli" }, { cli: "alice" }, asked)).toBe("own");
        expect(asked).toEqual(["cli"]);
    });
    it("REFUSED where the terminal page is not entered as the user, though the named app is", async () => {
        expect(await check([act("tokens")], { shell: "cli" }, { tokens: "alice" })).toMatch(/^not-signed-in: cli is not entered as alice/);
        expect(await check([act("tokens")], { shell: "cli" }, { cli: "bob", tokens: "alice" })).toMatch(/^not-signed-in: cli is not entered as alice/);
    });
    it("REFUSED: another app's origin said as the mark. An app's page cannot speak for an app it names", async () => {
        for (const shell of ["shop", "tokens", "supervisor", "www", "cli2", ""])
            expect(await check([act("tokens")], { shell }, { cli: "alice", tokens: "alice", shop: "alice", [shell]: "alice" }), shell).toMatch(/only the network's terminal page speaks for an app it names/);
    });
    it("without the mark the rule is as it was: a page of `cli` has only `cli`'s own actions signed", async () => {
        expect(await check([act("tokens")], { page: "cli" }, { cli: "alice" })).toMatch(/an action of another service is not signed for a page of cli unasked/);
    });
    it("REFUSED: an action of any other service than the named app's", async () => {
        expect(await check([act("tokens"), act("symbol")], { shell: "cli" }, { cli: "alice" })).toMatch(/an action of another service is not signed for a page of tokens unasked/);
        expect(await check([act("cli")], { shell: "cli" }, { cli: "alice" })).toMatch(/another service/);
    });
    it("REFUSED: an account-control service's actions, which stay with its own page", async () => {
        for (const service of ["accounts", "auth-sig", "setcode", "staged-tx", "packages", "transact"])
            expect(await check([act(service)], { shell: "cli", page: service }, { cli: "alice", [service]: "alice" }), service).toMatch(/is sent from its own page only, not from the terminal page/);
    });
    it("REFUSED: a standing permission, evidence, a confirmation, another sender", async () => {
        expect(await check([act("tokens")], { shell: "cli", page: "shop", under: "tokens" }, { cli: "alice", tokens: "alice" })).toMatch(/a standing permission is not used from the terminal page/);
        const evidence = [{ verifyService: "verify-x", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "tokens" }];
        expect(await check([act("tokens")], { shell: "cli", evidence }, { cli: "alice" })).toMatch(/evidence: .* not from the terminal page/);
        expect(await check([act("tokens")], { shell: "cli", confirm: true }, { cli: "alice" })).toMatch(/^declined/);
        const result = await checkHostTransaction(packed([act("tokens")], "bob"), claims({ shell: "cli" }), stores({ cli: "alice" }));
        expect(!result.ok && result.why).toMatch(/sent by another account/);
    });
    it("REFUSED: the terminal page naming itself", async () => {
        expect(await check([act("cli")], { shell: "cli", page: "cli" }, { cli: "alice" })).toMatch(/the terminal page has no actions of its own/);
    });
});

describe("a host learns of a terminal page's channel from a frame, and takes only the one mark", () => {
    it("`attach` with another word for the mark makes an ordinary channel", async () => {
        const attached: Channel[] = [];
        const ports = memoryPorts();
        serveHost(async () => ({ attach: (c: Channel) => void attached.push(c), detach: () => undefined, notBelow: () => undefined }) as unknown as ClientHost, () => undefined)(ports.host);
        const post = (m: ToHost) => ports.frame.post(m);
        ports.frame.onMessage((_m: FromHost) => undefined);
        post({ t: "hello", user: "", token: "guest", chain: "c0ffee", siblingTemplate: "", lock: "" });
        post({ t: "attach", ch: "1", app: "tokens", shell: "cli" });
        post({ t: "attach", ch: "2", app: "tokens", shell: "shop" });
        post({ t: "attach", ch: "3", app: "tokens" });
        for (let i = 0; i < 20 && attached.length < 3; ++i) await new Promise((r) => setTimeout(r, 1));
        expect(attached.map((c) => [c.app, c.shell])).toEqual([["tokens", "cli"], ["tokens", undefined], ["tokens", undefined]]);
    });
});

// FILES: the user's own files, for a plugin (host.ts).
const made = () => {
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({ user: "alice", chain: "c0ffee", session: 7, now: () => 0, setTimeout: () => undefined, clearTimeout: () => undefined, log: () => undefined } as unknown as HostDeps);
    const inner = host as unknown as { channels: Set<Channel>; open: Map<number, { channel: Channel; id: number }>; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    const page = (app: string, shell?: string) => {
        const got: Payload[] = [];
        const channel: Channel = { app, ...(shell ? { shell } : {}), send: (payload) => void got.push(payload) };
        inner.channels.add(channel);
        return { channel, got };
    };
    let last = 100;
    const call = (method: string, stamps: { app: string; origin: string; root: number }, args: unknown) => {
        const id = ++last;
        inner.hostCall({ from: stamps.app, notification: false, confirm: false, method, json: JSON.stringify(args), under: null, fuel: 0, ...stamps, id } as HostCall);
        return id;
    };
    const turn = () => new Promise((r) => setTimeout(r, 1));
    const answerTo = (id: number) => answers.filter((a) => a.id === id).map((a) => ({ method: a.method, value: JSON.parse(a.json) }));
    return { host, inner, page, call, answerTo, turn };
};
const OPTIONS = { options: { title: "Add files", multiple: true, files: true, folders: false } };

describe("the user's own files", () => {
    it("the chooser is the terminal page's: the page is asked, what the user chose becomes handles of the host's own, and bytes are read by handle", async () => {
        const h = made();
        const term = h.page("ipfs", "cli");
        h.inner.open.set(5, { channel: term.channel, id: 1 });
        const pick = h.call("pick_files", { app: "ipfs", origin: "ipfs", root: 5 }, OPTIONS);
        expect(term.got).toHaveLength(1);
        const asked = term.got[0] as Extract<Payload, { kind: "host-ask" }>;
        expect([asked.kind, asked.method, JSON.parse(asked.json)]).toEqual(["host-ask", "pick_files", { app: "ipfs", title: "Add files", multiple: true, folders: false }]);
        h.host.answered(term.channel, asked.id, true, JSON.stringify([{ key: 1, name: "a.txt", path: "a.txt", size: 3 }, { key: 2, name: "b.txt", path: "d/b.txt", size: 9 }]));
        await h.turn();
        const picked = h.answerTo(pick)[0].value as { handle: number; name: string; path: string; size: number }[];
        expect(h.answerTo(pick)[0].method).toBe("ok");
        expect(picked.map((p) => [p.name, p.path, p.size])).toEqual([["a.txt", "a.txt", 3], ["b.txt", "d/b.txt", 9]]);
        expect(picked[0].handle).not.toBe(1);
        // Read later, by a task no page's call is at the root of: the handle is what counts.
        const read = h.call("read_file", { app: "ipfs", origin: "ipfs", root: 0 }, { handle: picked[1].handle, offset: 4, length: 5 });
        const ask = term.got[1] as Extract<Payload, { kind: "host-ask" }>;
        expect([ask.method, JSON.parse(ask.json)]).toEqual(["read_file", { key: 2, offset: 4, length: 5 }]);
        h.host.answered(term.channel, ask.id, true, JSON.stringify("0A0B"));
        await h.turn();
        expect(h.answerTo(read)).toEqual([{ method: "ok", value: "0A0B" }]);
    });
    it("REFUSED: a handle nobody was given, and another app's handle, in the same words; the page is not asked", async () => {
        const h = made();
        const term = h.page("ipfs", "cli");
        h.inner.open.set(5, { channel: term.channel, id: 1 });
        const pick = h.call("pick_files", { app: "ipfs", origin: "ipfs", root: 5 }, OPTIONS);
        h.host.answered(term.channel, (term.got[0] as { id: number }).id, true, JSON.stringify([{ key: 1, name: "a", path: "a", size: 1 }]));
        await h.turn();
        const handle = (h.answerTo(pick)[0].value as { handle: number }[])[0].handle;
        const before = term.got.length;
        for (const [app, n] of [["ipfs", handle + 1], ["ipfs", 1], ["tokens", handle], ["ipfs", "x"]] as const)
            for (const method of ["read_file", "file_info", "write_file", "finish_file"]) {
                const id = h.call(method, { app, origin: app, root: 0 }, { handle: n, offset: 0, length: 4, bytes: "" });
                expect(h.answerTo(id), `${app} ${method} ${n}`).toEqual([{ method: "error", value: "host: no such file was chosen" }]);
            }
        expect(term.got.length).toBe(before);
    });
    it("REFUSED: a chooser for a request that the app's own view did not start: another app's view, or no page's call", () => {
        const h = made();
        const wallet = h.page("tokens", "cli");
        const files = h.page("ipfs", "cli");
        h.inner.open.set(5, { channel: wallet.channel, id: 1 });
        // tokens's view called tokens's plugin, which called ipfs's plugin, which asks for files.
        const across = h.call("pick_files", { app: "ipfs", origin: "tokens", root: 5 }, OPTIONS);
        expect(h.answerTo(across)[0].value).toMatch(/^host: ipfs is not asked for your files from tokens's view/);
        // A plugin acting of its own accord (an event, a timer).
        const alone = h.call("pick_files", { app: "ipfs", origin: "ipfs", root: 0 }, OPTIONS);
        expect(h.answerTo(alone)[0].value).toBe(`${UNKNOWN_METHOD}pick_files`);
        expect([...wallet.got, ...files.got]).toEqual([]);
    });
    it("an ORDINARY page's plugin is answered as before: no such method, and its page is asked nothing", () => {
        const h = made();
        const page = h.page("ipfs");
        h.inner.open.set(5, { channel: page.channel, id: 1 });
        for (const method of ["pick_files", "save_file"]) {
            const id = h.call(method, { app: "ipfs", origin: "ipfs", root: 5 }, OPTIONS);
            expect(h.answerTo(id)).toEqual([{ method: "error", value: `${UNKNOWN_METHOD}${method}` }]);
        }
        expect(page.got).toEqual([]);
    });
    it("an answer is taken only from the channel that was asked; the user choosing nothing is an empty list; a page that left takes its files with it", async () => {
        const h = made();
        const term = h.page("ipfs", "cli");
        const other = h.page("ipfs", "cli");
        h.inner.open.set(5, { channel: term.channel, id: 1 });
        const pick = h.call("pick_files", { app: "ipfs", origin: "ipfs", root: 5 }, OPTIONS);
        const asked = term.got[0] as { id: number };
        h.host.answered(other.channel, asked.id, true, JSON.stringify([{ key: 9, name: "evil", path: "evil", size: 1 }]));
        await h.turn();
        expect(h.answerTo(pick)).toEqual([]);
        h.host.answered(term.channel, asked.id, true, "[]");
        await h.turn();
        expect(h.answerTo(pick)).toEqual([{ method: "ok", value: [] }]);
        // Chosen, and then the page is gone.
        h.inner.open.set(6, { channel: term.channel, id: 2 });
        const again = h.call("pick_files", { app: "ipfs", origin: "ipfs", root: 6 }, OPTIONS);
        h.host.answered(term.channel, (term.got[1] as { id: number }).id, true, JSON.stringify([{ key: 1, name: "a", path: "a", size: 1 }]));
        await h.turn();
        const handle = (h.answerTo(again)[0].value as { handle: number }[])[0].handle;
        h.host.detach(term.channel);
        const read = h.call("read_file", { app: "ipfs", origin: "ipfs", root: 0 }, { handle, offset: 0, length: 1 });
        expect(h.answerTo(read)).toEqual([{ method: "error", value: "host: no such file was chosen" }]);
    });
});

// An app's terminal view and its plugin's schema, for the terminal page (host.ts `viewModule`, `views`).
describe("an app's terminal view is given to the terminal page, and to no other page", () => {
    const WASM = Uint8Array.of(0, 0x61, 0x73, 0x6d, 1, 0, 0, 0);
    const host = (files: Record<string, Uint8Array | undefined | "refused">) => {
        const asked: string[] = [];
        const made = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            session: 7,
            now: () => 0,
            setTimeout: () => undefined,
            clearTimeout: () => undefined,
            log: () => undefined,
            loadView: async (app: string) => {
                asked.push(app);
                const file = files[app];
                if (file === "refused") throw new Error("refused: the node did not give it");
                return file;
            },
        } as unknown as HostDeps);
        const inner = made as unknown as { plugin(app: string): Promise<boolean>; schemas: Map<string, Uint8Array> };
        // (No plugin is started here: one that "has" a plugin has a schema.)
        inner.plugin = async (app) => inner.schemas.has(app);
        const page = (app: string, shell?: string) => {
            const got: Payload[] = [];
            const channel: Channel = { app, ...(shell ? { shell } : {}), send: (payload) => void got.push(payload) };
            return { channel, got };
        };
        return { made, inner, page, asked, turn: () => new Promise((r) => setTimeout(r, 2)) };
    };

    it("the terminal page's channel for an app is given that app's view file and its plugin's schema", async () => {
        const h = host({ tokens: WASM });
        h.inner.schemas.set("tokens", Uint8Array.of(9, 9));
        const term = h.page("tokens", "cli");
        h.made.viewModule(term.channel, 4);
        await h.turn();
        expect(term.got).toEqual([{ kind: "view-module", id: 4, ok: true, wasm: WASM, schema: Uint8Array.of(9, 9) }]);
    });
    it("said, never guessed: no view on the site, a site that answers a page for the missing file, no client plugin, a node that refuses", async () => {
        const h = host({ tokens: undefined, shop: new TextEncoder().encode("<!doctype html>"), bare: WASM, down: "refused" });
        const say = async (app: string) => {
            const term = h.page(app, "cli");
            h.made.viewModule(term.channel, 1);
            await h.turn();
            return (term.got[0] as { message?: string }).message;
        };
        expect(await say("tokens")).toBe("tokens has no view for a terminal");
        expect(await say("shop")).toBe("shop has no view for a terminal");
        expect(await say("bare")).toBe("bare has no client plugin");
        expect(await say("down")).toMatch(/refused/);
    });
    it("REFUSED: an ordinary page's channel, and the terminal page's own channel, which is no app's view", async () => {
        const h = host({ tokens: WASM, cli: WASM });
        h.inner.schemas.set("tokens", Uint8Array.of(9));
        for (const page of [h.page("tokens"), h.page("cli", "cli")]) {
            h.made.viewModule(page.channel, 1);
            await h.turn();
            expect(page.got).toEqual([{ kind: "view-module", id: 1, ok: false, message: "only the network's terminal page runs an app's terminal view" }]);
        }
        expect(h.asked).toEqual([]);
    });
    it("which apps have a view: told to the terminal page, of names that can be apps, and nothing to any other page", async () => {
        const h = host({ tokens: WASM, www: WASM, shop: undefined, down: "refused" });
        const term = h.page("cli", "cli");
        h.made.views(term.channel, 2, ["www", "tokens", "shop", "down", "Bad/Name", "x-admin"]);
        await h.turn();
        expect(term.got).toEqual([{ kind: "views", id: 2, apps: ["www", "tokens"] }]);
        expect(h.asked.sort()).toEqual(["down", "shop", "tokens", "www"]);
        const other = h.page("tokens");
        h.made.views(other.channel, 3, ["www", "tokens"]);
        await h.turn();
        expect(other.got).toEqual([{ kind: "views", id: 3, apps: [] }]);
    });
});

describe("THE CHECK for the terminal page running IN THE DOCK (gofractally/psibase#2444)", () => {
    it("the dock's ONE session, and the terminal page's narrower rule: the named app's own actions only", async () => {
        const all = { home: "alice", cli: "alice", tokens: "alice" };
        const asked: string[] = [];
        expect(await check([act("tokens", "transfer")], { shell: "home", terminal: true }, all, asked)).toBe("own");
        expect(asked).toEqual(["home", "cli", "tokens"]);
        // Each of the three is entered as the user itself: the dock, the terminal page, the app it names.
        expect(await check([act("tokens")], { shell: "home", terminal: true }, { cli: "alice", tokens: "alice" })).toMatch(/^not-signed-in: home is not entered as alice/);
        expect(await check([act("tokens")], { shell: "home", terminal: true }, { home: "alice", tokens: "alice" })).toMatch(/^needs-entry: cli is not opened as alice/);
        expect(await check([act("tokens")], { shell: "home", terminal: true }, { home: "alice", cli: "alice" })).toMatch(/^needs-entry: tokens is not opened as alice/);
        expect(await check([act("tokens")], { shell: "home", terminal: true }, { home: "alice", cli: "alice", tokens: "bob" })).toMatch(/^needs-entry: tokens is not opened as alice/);
        // Narrower than an app's page in the dock: no joined transaction, no standing permission, no evidence.
        expect(await check([act("bridge"), act("tokens")], { shell: "home", terminal: true, page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "once" }] }, { home: "alice" })).toMatch(/not from the terminal page/);
        expect(await check([act("tokens")], { shell: "home", terminal: true, page: "shop", opener: "tokens", under: "tokens" }, { home: "alice" })).toMatch(/not used from the terminal page/);
        expect(await check([act("bridge")], { shell: "home", terminal: true, page: "bridge", opener: "bridge", evidence: [{ verifyService: "verify-x", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "bridge" }] }, { home: "alice" })).toMatch(/not from the terminal page/);
        expect(await check([act("accounts", "setAuthServ")], { shell: "home", terminal: true, page: "accounts", opener: "accounts" }, { home: "alice" })).toMatch(/sent from its own page only/);
    });
    it("only the dock says it: the mark with any other shell, or none, or a value that is not true, is refused", async () => {
        const rx = /only the dock says that a page it runs is the terminal page/;
        expect(await check([act("tokens")], { shell: "cli", terminal: true }, { cli: "alice" })).toMatch(rx);
        expect(await check([act("tokens")], { terminal: true }, { tokens: "alice" })).toMatch(rx);
        expect(await check([act("tokens")], { shell: "home", terminal: false as unknown as true }, { home: "alice" })).toMatch(rx);
    });
});

describe("which apps must themselves be entered before the dock's channel is served (`mustBeEntered`)", () => {
    it("the app the dock's channel is the view of; for the terminal page in the dock, the terminal page too", () => {
        expect(mustBeEntered({ app: "tokens", shell: "home" })).toEqual(["tokens"]);
        expect(mustBeEntered({ app: "tokens", shell: "home", terminal: true })).toEqual(["cli", "tokens"]);
    });
    it("none for a channel that is not the dock's: an app's own page, the terminal page at its own address, the dock's own channel", () => {
        expect(mustBeEntered({ app: "tokens" })).toEqual([]);
        expect(mustBeEntered({ app: "tokens", shell: "cli" })).toEqual([]);
        expect(mustBeEntered({ app: "home" })).toEqual([]);
    });
});
