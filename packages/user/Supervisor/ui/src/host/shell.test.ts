// @vitest-environment node
// THE ONE PAGE THAT NAMES THE APP A CHANNEL IS THE VIEW OF IS THE DOCK'S (shell.ts):
// what is admitted for it, and that every other origin's page is refused, the
// reserved name `cli` as any other, at each place a transaction passes on its way
// to the key (consent.ts), where a channel is made (viewOf), and where a host
// learns of one (remote.ts). What a plugin that asks for the user's own files
// is answered (host.ts) is here too.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Claims, type ConsentStores, checkHostTransaction } from "./consent";
import { type Channel, ClientHost, type HostDeps, type Payload, UNKNOWN_METHOD } from "./host";
import { type FromHost, type ToHost, memoryPorts, serveHost } from "./remote";
import { isShell, markOf, shellOf, viewOf } from "./shell";
import { accountNumber, packTransaction } from "./transaction";
import { type ClaimsNamed, channelOf, claimsNamed, named, pageNamed } from "../test/named";

// (An origin's app as whoever read the origin holds it, the name with its number: ../test/named.ts `pageNamed`.)
const of = pageNamed;

describe("which app a channel is the view of", () => {
    it("is the origin's own app, with no mark, when the page names none: every page, one of the reserved name `cli` too", () => {
        expect(viewOf(of("tokens"), undefined)).toEqual({ app: of("tokens"), shell: undefined });
        expect(viewOf(of("cli"), undefined)).toEqual({ app: of("cli"), shell: undefined });
    });
    it("REFUSED: a page of any origin but the dock's that names a view, its own app's included; nothing is opened for it", () => {
        for (const origin of ["tokens", "shop", "supervisor", "www", "vault", "cli", "cli2", "clis", "x-cli", "cli-x", ""])
            for (const named of ["tokens", origin, "cli"]) expect(viewOf(of(origin), named), `${origin} names ${named}`).toBeUndefined();
    });
    it("only the dock's name is the mark", () => {
        expect(isShell("home")).toBe(true);
        for (const other of ["cli", "tokens", "", "HOME", "home ", undefined, null, true]) expect(isShell(other)).toBe(false);
    });
    // (gofractally/psibase#2444): the dock holds one frame for every app it shows, and names the app.
    it("the dock's page names the app a channel is the view of, and is the mark; a channel of its own is an ordinary page's", () => {
        // THE VIEW'S APP COMES WITH ITS OWN NUMBER, made where the dock's word for it is read. (The fault: the origin's.)
        expect(viewOf(of("home"), "tokens")).toEqual({ app: { name: "tokens", number: accountNumber("tokens") }, shell: "home" });
        expect(viewOf(of("home"), undefined)).toEqual({ app: of("home"), shell: undefined });
        expect(isShell("home")).toBe(true);
        // (A name that cannot be an app's is refused from the dock too.)
        for (const named of ["tokens/view", "", "Tokens", "x-admin", "a--b", "a".repeat(25), 7, null, {}, ["tokens"]]) expect(viewOf(of("home"), named), JSON.stringify(named)).toBeUndefined();
        for (const origin of ["homes", "home2", "x-home", "www"]) expect(viewOf(of(origin), "tokens"), origin).toBeUndefined();
    });
    it("WHETHER AN ORIGIN IS THE DOCK'S IS A COMPARE OF NUMBERS; the mark is the dock's name, and stands for the dock's name with its number", () => {
        const home = accountNumber("home")!;
        expect([shellOf(of("home")), shellOf(of("tokens")), shellOf(of(""))]).toEqual([{ name: "home", number: home }, undefined, undefined]);
        // (Two pairs no reader of an origin makes, written so that the member that is compared shows.)
        // THE FAULT: the names are compared, and each of the two answers the other's.
        expect(shellOf({ name: "tokens", number: home })).toEqual({ name: "home", number: home });
        expect(shellOf({ name: "home", number: accountNumber("tokens")! })).toBeUndefined();
        expect(viewOf({ name: "home", number: accountNumber("tokens")! }, "shop")).toBeUndefined();
        // The mark: known by its letters, and what it stands for holds the number the list was loaded with.
        expect([markOf("home"), markOf("cli"), markOf(""), markOf(undefined), markOf(home)]).toEqual([{ name: "home", number: home }, undefined, undefined, undefined, undefined]);
    });
});

const act = (service: string, method = "act") => ({ service, method, data: Uint8Array.of(1, 2, 3) });
const packed = (actions: ReturnType<typeof act>[], user = "alice") => packTransaction(named(actions.map((a) => ({ sender: user, ...a }))));
const stores = (entered: Record<string, string | undefined>, asked: string[] = []): ConsentStores => ({
    enteredAs: async (app) => (asked.push(app), entered[app]),
    verifiers: async () => ["verify-x"],
});
// (Written by name; handed to the check as it holds them, each account a number: ../test/named.ts.)
const claims = (change: Partial<ClaimsNamed> = {}): Claims => claimsNamed({ user: "alice", page: "tokens", opener: "tokens", under: undefined, confirm: false, ...change });
const check = async (actions: ReturnType<typeof act>[], change: Partial<ClaimsNamed>, entered: Record<string, string | undefined>, asked: string[] = []) => {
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
        expect(await check([act("bridge")], { shell: "home", page: "bridge", opener: "bridge", evidence: [{ verifyService: accountNumber("verify-x")!, claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: accountNumber("bridge")! }] }, { home: "alice" })).toBe("own");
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
    it("REFUSED: a mark that is not the dock's, the reserved name `cli` as any other. An app's page cannot speak for an app it names, wherever the user is entered", async () => {
        for (const shell of ["cli", "shop", "tokens", "supervisor", "www", "cli2", ""])
            expect(await check([act("tokens")], { shell }, { cli: "alice", tokens: "alice", shop: "alice", [shell]: "alice" }), shell).toMatch(/only the dock speaks for an app it names/);
    });
    it("without a mark the reserved name `cli` is an app like any other: a page of `cli` has `cli`'s own actions signed, and no other's", async () => {
        const asked: string[] = [];
        expect(await check([act("cli")], { page: "cli", opener: "cli" }, { cli: "alice" }, asked)).toBe("own");
        expect(asked).toEqual(["cli"]);
        expect(await check([act("tokens")], { page: "cli" }, { cli: "alice" })).toMatch(/an action of another service is not signed for a page of cli unasked/);
    });
});

describe("a host learns of a channel from a frame, and takes only the dock's mark", () => {
    it("`attach` with a mark that is not the dock's, or with `terminal`, or for a text that is no account's name, makes NO channel; a channel that is made holds its app's NUMBER, made where the frame's word is read", async () => {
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
        // (No account's literal name: it has no number, so there is no channel to hold one.)
        post({ t: "attach", ch: "7", app: "Not An Account" });
        post({ t: "attach", ch: "8", app: "" });
        post({ t: "attach", ch: "5", app: "tokens" });
        post({ t: "attach", ch: "6", app: "tokens", shell: "home" });
        // (The two that are taken come last: when they are here, the six before them have been read.)
        for (let i = 0; i < 20 && attached.length < 2; ++i) await new Promise((r) => setTimeout(r, 1));
        const tokens = accountNumber("tokens");
        expect(attached.map((c) => [c.app, c.number, c.shell])).toEqual([["tokens", tokens, undefined], ["tokens", tokens, "home"]]);
    });
});

// THE USER'S OWN FILES, for a plugin (psibase_client_plugin::host): this host has no such service (host.ts).
const made = () => {
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({ user: "alice", chain: "c0ffee", session: 7, now: () => 0, setTimeout: () => undefined, clearTimeout: () => undefined, log: () => undefined } as unknown as HostDeps);
    const inner = host as unknown as { channels: Set<Channel>; open: Map<number, { channel: Channel; id: number }>; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    const page = (app: string) => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app, send: (payload) => void got.push(payload) });
        inner.channels.add(channel);
        return { channel, got };
    };
    let last = 100;
    const call = (method: string, stamps: { app: string; origin: string; root: number }, args: unknown) => {
        const id = ++last;
        inner.hostCall({ from: stamps.app, own: stamps.origin === stamps.app && stamps.root !== 0, notification: false, method, json: JSON.stringify(args), ...stamps, id });
        return id;
    };
    const answerTo = (id: number) => answers.filter((a) => a.id === id).map((a) => ({ method: a.method, value: JSON.parse(a.json) }));
    return { inner, page, call, answerTo };
};
const OPTIONS = { options: { title: "Add files", multiple: true, files: true, folders: false } };

describe("the user's own files", () => {
    it("each of the six calls of a page's plugin is answered: no such method, the one answer a plugin falls back on; and its page is asked nothing", () => {
        const h = made();
        const page = h.page("ipfs");
        h.inner.open.set(5, { channel: page.channel, id: 1 });
        const calls: [string, unknown][] = [
            ["pick_files", OPTIONS],
            ["save_file", { suggested_name: "notes.txt" }],
            ["file_info", { handle: 1 }],
            ["read_file", { handle: 1, offset: 0, length: 16 }],
            ["write_file", { handle: 1, offset: 0, bytes: "00" }],
            ["finish_file", { handle: 1 }],
        ];
        for (const [method, args] of calls) {
            const id = h.call(method, { app: "ipfs", origin: "ipfs", root: 5 }, args);
            expect(h.answerTo(id), method).toEqual([{ method: "error", value: `${UNKNOWN_METHOD}${method}` }]);
        }
        expect(page.got).toEqual([]);
    });
});
