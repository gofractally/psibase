// @vitest-environment node
// THE ONE PAGE THAT NAMES THE APP A CHANNEL IS THE VIEW OF IS THE DOCK'S (shell.ts):
// what is admitted for it, and that every other origin's page is refused, the
// held name `cli` as any other, at each place a transaction passes on its way
// to the key (consent.ts), where a channel is made (viewOf), and where a host
// learns of one (remote.ts). What a page that is no such page is answered for
// the user's own files and for an app's terminal view (host.ts) is here too.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Claims, type ConsentStores, checkHostTransaction, checkSubmit } from "./consent";
import { type Channel, ClientHost, type HostDeps, type Payload, UNKNOWN_METHOD } from "./host";
import { type FromHost, type ToHost, memoryPorts, serveHost } from "./remote";
import { isShell, viewOf } from "./shell";
import { packTransaction } from "./transaction";

describe("which app a channel is the view of", () => {
    it("is the origin's own app, with no mark, when the page names none: every page, one of the held name `cli` too", () => {
        expect(viewOf("tokens", undefined)).toEqual({ app: "tokens", shell: undefined });
        expect(viewOf("cli", undefined)).toEqual({ app: "cli", shell: undefined });
    });
    it("REFUSED: a page of any origin but the dock's that names a view, its own app's included; nothing is opened for it", () => {
        for (const origin of ["tokens", "shop", "supervisor", "www", "vault", "cli", "cli2", "clis", "x-cli", "cli-x", ""])
            for (const named of ["tokens", origin, "cli"]) expect(viewOf(origin, named), `${origin} names ${named}`).toBeUndefined();
    });
    it("only the dock's name is the mark", () => {
        expect(isShell("home")).toBe(true);
        for (const other of ["cli", "tokens", "", "HOME", "home ", undefined, null, true]) expect(isShell(other)).toBe(false);
    });
    // (gofractally/psibase#2444): the dock holds one frame for every app it shows, and names the app.
    it("the dock's page names the app a channel is the view of, and is the mark; a channel of its own is an ordinary page's", () => {
        expect(viewOf("home", "tokens")).toEqual({ app: "tokens", shell: "home" });
        expect(viewOf("home", undefined)).toEqual({ app: "home", shell: undefined });
        expect(isShell("home")).toBe(true);
        // (A name that cannot be an app's is refused from the dock too.)
        for (const named of ["tokens/view", "", "Tokens", "x-admin", "a--b", "a".repeat(25), 7, null, {}, ["tokens"]]) expect(viewOf("home", named), JSON.stringify(named)).toBeUndefined();
        for (const origin of ["homes", "home2", "x-home", "www"]) expect(viewOf(origin, "tokens"), origin).toBeUndefined();
    });
});

const act = (service: string, method = "act") => ({ service, method, data: Uint8Array.of(1, 2, 3) });
const packed = (actions: ReturnType<typeof act>[], user = "alice") => packTransaction(actions.map((a) => ({ sender: user, ...a })));
const stores = (entered: Record<string, string | undefined>, asked: string[] = []): ConsentStores => ({
    enteredAs: async (app) => (asked.push(app), entered[app]),
    autoFill: async () => ({ ok: false, why: "not asked here" }),
    verifiers: async () => ["verify-x"],
});
const claims = (change: Partial<Claims> = {}): Claims => ({ user: "alice", page: "tokens", opener: "tokens", under: undefined, fuel: 0, confirm: false, ...change });
const check = async (actions: ReturnType<typeof act>[], change: Partial<Claims>, entered: Record<string, string | undefined>, asked: string[] = []) => {
    const result = await checkHostTransaction(packed(actions), claims(change), stores(entered, asked));
    return result.ok ? result.checked.branch : result.why;
};

describe("THE CHECK for a page that names the app it shows", () => {
    it("THE DOCK: an app's page there has what its own page has, under the dock's ONE session: its own actions, a transaction several apps' plugins built, a standing permission, evidence; an account-control service's own page too", async () => {
        const asked: string[] = [];
        expect(await check([act("tokens", "transfer")], { shell: "home" }, { home: "alice" }, asked)).toBe("own");
        expect(asked).toEqual(["home"]);
        expect(await check([act("tokens")], { shell: "home" }, { tokens: "alice" })).toMatch(/^not-signed-in: home is not entered as alice/);
        // Another app's action with nobody's word: refused, as on the app's own page.
        expect(await check([act("tokens"), act("symbol")], { shell: "home" }, { home: "alice" })).toMatch(/an action of another service is not signed for a page of tokens unasked/);
        // JOINED: the bridge's page in the dock, the wallet's transfer allowed by the wallet's own plugin. The joined
        // service's session is the dock's too: nothing is asked of the wallet's own host.
        const joined: string[] = [];
        expect(await check([act("bridge"), act("tokens", "transfer")], { shell: "home", page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "once" }] }, { home: "alice" }, joined)).toBe("joined");
        expect(joined).toEqual(["home", "home"]);
        expect(await check([act("bridge"), act("tokens", "transfer")], { shell: "home", page: "bridge", opener: "bridge", joined: [{ service: "tokens", how: "standing" }] }, { home: "alice" })).toBe("joined");
        // STANDING, and evidence.
        expect(await check([act("tokens", "transfer")], { shell: "home", page: "shop", opener: "tokens", under: "tokens" }, { home: "alice" })).toBe("standing");
        expect(await check([act("bridge")], { shell: "home", page: "bridge", opener: "bridge", evidence: [{ verifyService: "verify-x", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "bridge" }] }, { home: "alice" })).toBe("own");
        // An account-control service's own page there sends its own actions, as from its own address, under the
        // dock's session (and only its own). The dock has no actions of its own.
        const guarded: string[] = [];
        expect(await check([act("accounts", "setAuthServ")], { shell: "home", page: "accounts", opener: "accounts" }, { home: "alice" }, guarded)).toBe("own");
        expect(guarded).toEqual(["home"]);
        expect(await check([act("accounts", "setAuthServ")], { shell: "home", page: "tokens", opener: "tokens" }, { home: "alice" })).toMatch(/an action of another service is not signed for a page of tokens unasked/);
        expect(await check([act("home")], { shell: "home", page: "home", opener: "home" }, { home: "alice" })).toMatch(/has no actions of its own/);
    });
    it("THE DOCK'S MARK lifts no rule that holds for every page: a transaction to be confirmed, and one that carries another account's action, are refused under it too", async () => {
        expect(await check([act("tokens")], { shell: "home", confirm: true }, { home: "alice" })).toMatch(/^declined/);
        const other = await checkHostTransaction(packed([act("tokens")], "bob"), claims({ shell: "home" }), stores({ home: "alice" }));
        expect(!other.ok && other.why).toMatch(/sent by another account/);
    });
    it("REFUSED: a mark that is not the dock's, the held name `cli` as any other. An app's page cannot speak for an app it names, wherever the user is entered", async () => {
        for (const shell of ["cli", "shop", "tokens", "supervisor", "www", "cli2", ""])
            expect(await check([act("tokens")], { shell }, { cli: "alice", tokens: "alice", shop: "alice", [shell]: "alice" }), shell).toMatch(/only the dock speaks for an app it names/);
    });
    it("REFUSED: a claim that says `terminal`, with the dock's mark, with another, with none, true or false: no page is marked so", async () => {
        const rx = /no page is marked as a terminal's/;
        expect(await check([act("tokens", "transfer")], { shell: "home", terminal: true }, { home: "alice" })).toMatch(rx);
        expect(await check([act("tokens")], { shell: "home", terminal: false as unknown as true }, { home: "alice" })).toMatch(rx);
        expect(await check([act("tokens")], { terminal: true }, { tokens: "alice" })).toMatch(rx);
        expect(await check([act("tokens")], { shell: "cli", terminal: true }, { cli: "alice" })).toMatch(/only the dock speaks for an app it names/);
    });
    it("REFUSED where a transaction is handed on to be signed (`checkSubmit`) too: a request that says `terminal`, true or false, though the rest of it is one that is signed", async () => {
        const said = (terminal?: boolean) =>
            checkSubmit({ actions: [act("tokens", "transfer")], confirm: false, under: undefined, fuel: 0, opener: "tokens", ...(terminal === undefined ? {} : { terminal }) }, "tokens", "alice", stores({ home: "alice" }), "home").then(
                (checked) => checked.branch,
                (e: Error) => e.message,
            );
        expect(await said(true)).toMatch(/no page is marked as a terminal's/);
        expect(await said(false)).toMatch(/no page is marked as a terminal's/);
        // (The same request without the word is signed: the two above were refused for the word alone.)
        expect(await said()).toBe("own");
    });
    it("without a mark the held name `cli` is an app like any other: a page of `cli` has `cli`'s own actions signed, and no other's", async () => {
        const asked: string[] = [];
        expect(await check([act("cli")], { page: "cli", opener: "cli" }, { cli: "alice" }, asked)).toBe("own");
        expect(asked).toEqual(["cli"]);
        expect(await check([act("tokens")], { page: "cli" }, { cli: "alice" })).toMatch(/an action of another service is not signed for a page of cli unasked/);
    });
});

describe("a host learns of a channel from a frame, and takes only the dock's mark", () => {
    it("`attach` with a mark that is not the dock's, or with `terminal`, makes NO channel", async () => {
        const attached: Channel[] = [];
        const ports = memoryPorts();
        serveHost(async () => ({ attach: (c: Channel) => void attached.push(c), detach: () => undefined, notBelow: () => undefined }) as unknown as ClientHost, () => undefined)(ports.host);
        const post = (m: ToHost) => ports.frame.post(m);
        ports.frame.onMessage((_m: FromHost) => undefined);
        post({ t: "hello", user: "", token: "guest", chain: "c0ffee", siblingTemplate: "", lock: "" });
        post({ t: "attach", ch: "1", app: "tokens", shell: "cli" });
        post({ t: "attach", ch: "2", app: "tokens", shell: "shop" });
        post({ t: "attach", ch: "3", app: "tokens", shell: "home", terminal: true } as ToHost);
        post({ t: "attach", ch: "4", app: "tokens", terminal: false } as ToHost);
        post({ t: "attach", ch: "5", app: "tokens" });
        post({ t: "attach", ch: "6", app: "tokens", shell: "home" });
        // (The two that are taken come last: when they are here, the four before them have been read.)
        for (let i = 0; i < 20 && attached.length < 2; ++i) await new Promise((r) => setTimeout(r, 1));
        expect(attached.map((c) => [c.app, c.shell])).toEqual([["tokens", undefined], ["tokens", "home"]]);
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
    it("a page's plugin is answered: no such method, and its page is asked nothing", () => {
        const h = made();
        const page = h.page("ipfs");
        h.inner.open.set(5, { channel: page.channel, id: 1 });
        for (const method of ["pick_files", "save_file"]) {
            const id = h.call(method, { app: "ipfs", origin: "ipfs", root: 5 }, OPTIONS);
            expect(h.answerTo(id)).toEqual([{ method: "error", value: `${UNKNOWN_METHOD}${method}` }]);
        }
        expect(page.got).toEqual([]);
    });
});

// An app's terminal view and its plugin's schema (host.ts `viewModule`, `views`): no page is given them.
describe("an app's terminal view is given to no page", () => {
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

    it("REFUSED: a page's channel, at its own address or in the dock; no file is asked for", async () => {
        const h = host({ tokens: WASM });
        h.inner.schemas.set("tokens", Uint8Array.of(9));
        for (const page of [h.page("tokens"), h.page("tokens", "home")]) {
            h.made.viewModule(page.channel, 1);
            await h.turn();
            expect(page.got).toEqual([{ kind: "view-module", id: 1, ok: false, message: "only the network's terminal page runs an app's terminal view" }]);
        }
        expect(h.asked).toEqual([]);
    });
    it("which apps have a view: nothing is told to a page", async () => {
        const h = host({ tokens: WASM, www: WASM });
        const other = h.page("tokens");
        h.made.views(other.channel, 3, ["www", "tokens"]);
        await h.turn();
        expect(other.got).toEqual([{ kind: "views", id: 3, apps: [] }]);
        expect(h.asked).toEqual([]);
    });
});
