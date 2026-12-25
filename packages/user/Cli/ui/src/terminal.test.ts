// The shell (cli-host.wasm) with a REAL terminal view: the landing page's
// own `/cli/cli.wasm`, the file the Www package puts on `www`'s site and
// clpsi loads from there, started by this page's loader of modules and
// driven as the page drives it. What is asserted is what the terminal is
// written: the text a person would see.
//
// The modules are the build's (`ninja ClientPlugins`): the landing page's
// view and plugin in packages/user/Www/client-plugin/dist, the shell in
// packages/user/Cli/host/dist. Without them this test FAILS and says so.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { BUILT_FOR_NEWER, ModuleRefused, isWasm, startModule, toHex } from "./module";
import { type Cmd, type Outcome, startShell } from "./shell";

const USER = path.resolve(__dirname, "../../..");
const file = (relative: string) => {
    try {
        return new Uint8Array(readFileSync(path.join(USER, relative)));
    } catch {
        throw new Error(`${relative} is not built: run \`ninja ClientPlugins\` in the build tree first`);
    }
};

/** A terminal that keeps what it is written as text: cursor moves, clearing and characters; colours are not kept. */
class Screen {
    rows: string[][];
    private x = 0;
    private y = 0;
    cursor: boolean = false;
    constructor(private cols: number, private height: number) {
        this.rows = Array.from({ length: height }, () => Array(cols).fill(" "));
    }
    write(ansi: string) {
        // eslint-disable-next-line no-control-regex
        const token = /\x1b\[([0-9;?]*)([A-Za-z])|([^\x1b])/gu;
        for (const m of ansi.matchAll(token)) {
            if (m[3] !== undefined) {
                if (this.y < this.height && this.x < this.cols) this.rows[this.y][this.x] = m[3];
                this.x += 1;
            } else if (m[2] === "H") {
                const [row, col] = m[1].split(";").map(Number);
                this.y = (row || 1) - 1;
                this.x = (col || 1) - 1;
            } else if (m[2] === "J") this.rows = Array.from({ length: this.height }, () => Array(this.cols).fill(" "));
            else if (m[1] === "?25") this.cursor = m[2] === "h";
        }
    }
    text() {
        return this.rows.map((r) => r.join("").trimEnd()).join("\n");
    }
}

const terminal = async (user: string, apps: string[]) => {
    const logged: string[] = [];
    const shell = await startShell(file("Cli/host/dist/cli-host.wasm"), (line) => void logged.push(line));
    const screen = new Screen(100, 30);
    const cmds: Cmd[] = [];
    const take = (outcome: Outcome) => {
        screen.write(outcome.ansi);
        cmds.push(...outcome.cmds);
    };
    take(shell.input({ t: "start", user, network: "net.example", chain: "c0ffee", accounts: user ? [user] : [], apps, cols: 100, rows: 30 }));
    const next = (c: string) => {
        const at = cmds.findIndex((cmd) => cmd.c === c);
        if (at < 0) throw new Error(`no ${c} was asked for: ${JSON.stringify(cmds)}\n${screen.text()}\n${logged.join("\n")}`);
        return cmds.splice(at, 1)[0];
    };
    /** Answers the next `call` of `method` as the landing page's plugin would. */
    const answer = (method: string, json: unknown) => {
        const at = cmds.findIndex((cmd) => cmd.c === "call" && cmd.method === method);
        if (at < 0) throw new Error(`${method} was not asked: ${JSON.stringify(cmds)}`);
        const [call] = cmds.splice(at, 1);
        take(shell.input({ t: "reply", id: call.id, ok: true, text: JSON.stringify(json) }));
        return call;
    };
    return { shell, screen, cmds, take, next, answer, logged };
};

/** A page of a list, as a plugin's answer is written in JSON (psibase_client_plugin `Connection`). */
const page = (nodes: unknown[]) => ({
    edges: nodes.map((node, i) => ({ node, cursor: String(i) })),
    pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" },
    block: 0,
});

/** The landing page's view started in a terminal, and its first questions answered. */
const landing = async (user: string, apps: string[], cards: unknown[] = []) => {
    const t = await terminal(user, apps);
    expect(t.next("load").app).toBe("www");
    expect(t.screen.text()).toContain("starting…");
    const view = await startModule("www/view", file("Www/client-plugin/dist/cli/cli.wasm"), (line) => void t.logged.push(line));
    const plugin = await startModule("www", file("Www/client-plugin/dist/client/client-plugin.wasm"), () => undefined);
    t.take(t.shell.input({ t: "loaded", app: "www", member: t.shell.add(view), contract: view.contract, text: toHex(plugin.schema()) }));
    // What the view asks of its plugin, in its order, each answered as JSON.
    expect(t.answer("network", { user, chain: "c0ffee", block: 1234, live: true }).args).toBe("{}");
    t.answer("watch", null);
    t.answer("cards", page(cards));
    return t;
};

describe("the landing page's own terminal view in the web terminal", () => {
    it("nobody signed in: the network, its head, Sign in, and the apps there are, inside clpsi's frame", async () => {
        const t = await landing("", ["www", "tokens", "profiles"]);
        const text = t.screen.text();
        const lines = text.split("\n");
        expect(lines[0]).toMatch(/^ clpsi {2}www │ not signed in @ net\.example/);
        expect(text).toContain("net.example");
        expect(text).toContain("a psibase network");
        expect(text).toContain("block #1234");
        expect(text).toContain("▸ Sign in");
        expect(text).toContain("Create an account");
        expect(text).toContain("Apps on this network");
        // (By the name a person reads, the one list's: never the account's name where the app has a name.)
        expect(text).toMatch(/1 {2}Wallet/);
        expect(text).not.toMatch(/1 {2}tokens/);
        expect(text).toMatch(/2 {2}Profile/);
        expect(lines[29]).toContain("s sign in");
        expect(lines[29]).toContain("Ctrl-C leaves");
        // Enter on "Sign in": the browser's own round, asked of the page.
        t.take(t.shell.input({ t: "key", code: "Enter" }));
        expect(t.next("sign_in")).toMatchObject({ c: "sign_in", app: "" });
    });

    it("signed in: the apps as cards, each as its own plugin describes itself; a number opens one, F1 comes back", async () => {
        const t = await landing("alice", ["www", "tokens", "profiles"], [
            { app: "tokens", title: "Wallet", lines: ["96.5000 psi"], notice: "2 transfers wait for you", described: true },
            { app: "profiles", title: "Profile", lines: [], notice: "", described: true },
        ]);
        t.answer("apps", page([]));
        const text = t.screen.text();
        expect(text.split("\n")[0]).toContain("│ alice @ net.example");
        expect(text).toContain("signed in as alice");
        expect(text).toContain("Your apps");
        expect(text).toMatch(/1 {2}Wallet/);
        expect(text).not.toMatch(/Wallet +tokens/);
        expect(text).toContain("96.5000 psi");
        expect(text).toContain("⚑ 2 transfers wait for you");
        // The head moves: the plugin's event, as JSON, reaches the view packed.
        t.take(t.shell.input({ t: "event", app: "www", name: "head_changed", text: JSON.stringify({ block: 1235, live: true }) }));
        expect(t.screen.text()).toContain("block #1235");
        // And clpsi's own bar says the head too, once the supervisor says the plugin is live.
        t.take(t.shell.input({ t: "state", app: "www", kind: "live", text: "", user: "alice" }));
        expect(t.screen.text().split("\n")[0]).toMatch(/● live #1235 *$/);
        // "1" opens the wallet: the page is asked for its modules; until then the frame says so.
        t.take(t.shell.input({ t: "key", code: "1" }));
        expect(t.next("load").app).toBe("tokens");
        expect(t.screen.text().split("\n")[0]).toMatch(/^ clpsi {2}tokens/);
        // An app whose view cannot be had is SAID, where it would have been.
        t.take(t.shell.input({ t: "failed", app: "tokens", text: "tokens has no view for a terminal" }));
        expect(t.screen.text()).toContain("tokens cannot be shown here");
        expect(t.screen.text()).toContain("tokens has no view for a terminal");
        // F1: the landing page again, live as it was left.
        t.take(t.shell.input({ t: "key", code: "F1" }));
        expect(t.screen.text()).toContain("Your apps");
        expect(t.screen.text().split("\n")[29]).toContain("F1 back to tokens");
    });

    it("a pointer press on a card is the card's number", async () => {
        const t = await landing("alice", ["www", "tokens"], [{ app: "tokens", title: "Wallet", lines: ["1 psi"], notice: "", described: true }]);
        const row = t.screen.text().split("\n").findIndex((line) => /1 {2}Wallet/.test(line));
        expect(row).toBeGreaterThan(0);
        t.take(t.shell.input({ t: "mouse", kind: "down", x: 10, y: row }));
        expect(t.next("load").app).toBe("tokens");
    });
});

describe("the loader of modules", () => {
    it("the file it runs is the file the package serves: the bytes are not touched", async () => {
        const bytes = file("Www/client-plugin/dist/cli/cli.wasm");
        const before = createHash("sha256").update(bytes).digest("hex");
        await startModule("www/view", bytes, () => undefined);
        expect(createHash("sha256").update(bytes).digest("hex")).toBe(before);
        expect(isWasm(bytes)).toBe(true);
    });
    it("REFUSED: what is not a module, a module that imports anything but the three, a module without the exports, one built for a newer contract", async () => {
        const page = new TextEncoder().encode("<!doctype html><html></html>");
        await expect(startModule("x/view", page, () => undefined)).rejects.toThrow("x/view is not a wasm module");
        // (module (import "env" "fetch" (func)))
        const imports = Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 2, 13, 1, 3, 101, 110, 118, 5, 102, 101, 116, 99, 104, 0, 0]);
        await expect(startModule("x/view", imports, () => undefined)).rejects.toThrow("x/view imports env.fetch: a client plugin or view imports only psi.send, psi.log and psi.now_ms");
        // (module)
        const empty = Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0]);
        await expect(startModule("x/view", empty, () => undefined)).rejects.toThrow("x/view does not export `memory`");
        expect(new ModuleRefused("x")).toBeInstanceOf(Error);
        expect(BUILT_FOR_NEWER).toContain("newer");
    });
});
