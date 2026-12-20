// The terminal across a change of the window's size: a REAL xterm.js (a
// terminal that is only written and resized needs no document), written
// first what the page writes first (`ENTER`), then what the REAL shell
// (cli-host.wasm) writes for the landing page's REAL terminal view, as
// main.ts does it: `term.resize`, then the shell is told the size and what
// it answers is written.
//
// The modules are the build's, as for terminal.test.ts: without them these
// tests FAIL and say so.
import { readFileSync } from "node:fs";
import path from "node:path";

import { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";

import { startModule, toHex } from "./module";
import { ENTER, shown } from "./screen";
import { type Cmd, type Input, startShell } from "./shell";

const USER = path.resolve(__dirname, "../../..");
const file = (relative: string) => {
    try {
        return new Uint8Array(readFileSync(path.join(USER, relative)));
    } catch {
        throw new Error(`${relative} is not built: run \`ninja ClientPlugins\` in the build tree first`);
    }
};

/** A terminal as the page makes it (no scrollback), and what it is written taken in before the next thing is done. */
const terminal = (cols: number, rows: number, scrollback = 0) => {
    const term = new Terminal({ cols, rows, scrollback, allowProposedApi: true });
    /** Written AND taken in: xterm.js takes what it is written in a later turn, and says when. If it throws there, it never says. */
    const write = (text: string) =>
        new Promise<void>((done, failed) => {
            const limit = setTimeout(() => failed(new Error("xterm.js never finished a write: it threw while taking it in")), 2000);
            term.write(text, () => {
                clearTimeout(limit);
                done();
            });
        });
    return { term, write };
};

/** A page of a list, as a plugin's answer is written in JSON. */
const page = (nodes: unknown[]) => ({
    edges: nodes.map((node, i) => ({ node, cursor: String(i) })),
    pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" },
    block: 0,
});

/** The landing page for alice in a terminal of `cols` by `rows`, its plugin live, as the page brings it up. */
const landing = async (cols: number, rows: number) => {
    const { term, write } = terminal(cols, rows);
    await write(ENTER);
    const shell = await startShell(file("Cli/host/dist/cli-host.wasm"), () => undefined);
    const cmds: Cmd[] = [];
    const feed = async (input: Input) => {
        const outcome = shell.input(input);
        cmds.push(...outcome.cmds);
        await write(outcome.ansi);
    };
    const answer = async (method: string, json: unknown) => {
        const at = cmds.findIndex((cmd) => cmd.c === "call" && cmd.method === method);
        if (at < 0) throw new Error(`${method} was not asked: ${JSON.stringify(cmds)}`);
        const [call] = cmds.splice(at, 1);
        await feed({ t: "reply", id: call.id, ok: true, text: JSON.stringify(json) });
    };
    await feed({ t: "start", user: "alice", network: "net.example", chain: "c0ffee", accounts: ["alice"], apps: ["www", "tokens"], cols, rows });
    const view = await startModule("www/view", file("Www/client-plugin/dist/cli/cli.wasm"), () => undefined);
    const plugin = await startModule("www", file("Www/client-plugin/dist/client/client-plugin.wasm"), () => undefined);
    await feed({ t: "loaded", app: "www", member: shell.add(view), text: toHex(plugin.schema()) });
    await answer("network", { user: "alice", chain: "c0ffee", block: 1234, live: true });
    await answer("watch", null);
    await answer("cards", page([{ app: "tokens", title: "Wallet", lines: ["96.5000 psi"], notice: "", described: true }]));
    await feed({ t: "state", app: "www", kind: "live", text: "", user: "alice" });
    await feed({ t: "event", app: "www", name: "head_changed", text: JSON.stringify({ block: 1235, live: true }) });
    /** The window changed: the terminal's size first, then the shell is told and draws for it (main.ts, the ResizeObserver). */
    const resize = async (cols: number, rows: number) => {
        term.resize(cols, rows);
        await feed({ t: "resize", cols, rows });
    };
    /** The same for sizes that come one on another: each before the terminal has taken in what was drawn for the last. */
    const rush = async (sizes: [number, number][]) => {
        for (const [cols, rows] of sizes) {
            term.resize(cols, rows);
            term.write(shell.input({ t: "resize", cols, rows }).ansi);
        }
        await write("");
    };
    return { term, feed, resize, rush, cmds };
};

/** The whole landing screen, from clpsi's title bar on the first row to its status bar on the last. */
const expectWhole = (term: Terminal, cols: number, rows: number) => {
    const lines = shown(term).split("\n");
    expect(lines).toHaveLength(rows);
    // (Both bars are drawn to the terminal's last column: their rows are as long as it is wide.)
    expect(lines[0]).toMatch(/^ clpsi {2}www │ alice @ net\.example .*● live #1235 $/);
    expect(lines[0]).toHaveLength(cols);
    expect(lines.join("\n")).toContain("Your apps");
    expect(lines[rows - 1]).toMatch(/Ctrl-C leaves {2}$/);
    expect(lines[rows - 1]).toHaveLength(cols);
    // (And nothing of a screen drawn for another size is left between them.)
    expect(lines.filter((line) => line.includes("clpsi  www"))).toHaveLength(1);
    expect(lines.filter((line) => line.includes("Ctrl-C leaves"))).toHaveLength(1);
    // What a person cannot see, and what the next size stands on: xterm.js has as many rows as its window and
    // none above it. (It wrapped no row again and pushed none up.)
    expect({ above: term.buffer.active.baseY, kept: term.buffer.active.length }).toEqual({ above: 0, kept: rows });
};

describe("the terminal when the window's size changes", () => {
    it("narrower and shorter, then wide again: the whole screen each time, and a key is still answered on it", async () => {
        const t = await landing(136, 39);
        expectWhole(t.term, 136, 39);
        await t.resize(86, 25);
        expectWhole(t.term, 86, 25);
        await t.resize(136, 39);
        expectWhole(t.term, 136, 39);
        // "1" opens the wallet, whose view cannot be had here: said on the screen.
        await t.feed({ t: "key", code: "1" });
        expect(t.cmds.some((cmd) => cmd.c === "load" && cmd.app === "tokens")).toBe(true);
        await t.feed({ t: "failed", app: "tokens", text: "tokens has no view for a terminal" });
        expect(shown(t.term)).toContain("tokens cannot be shown here");
    });

    it("narrower alone, wider alone, shorter alone: the whole screen at each", async () => {
        const t = await landing(136, 39);
        for (const [cols, rows] of [[86, 39], [136, 39], [150, 39], [150, 20], [60, 20], [61, 21], [136, 39]]) {
            await t.resize(cols, rows);
            expectWhole(t.term, cols, rows);
        }
    });

    it("a window's corner dragged in and out: sizes one on another, each before the last was drawn, and the whole screen at the end", async () => {
        const t = await landing(136, 39);
        await t.rush([[120, 34], [100, 30], [86, 25], [70, 18], [86, 25], [110, 31], [136, 39]]);
        expectWhole(t.term, 136, 39);
        await t.rush([[60, 12], [150, 45]]);
        expectWhole(t.term, 150, 45);
    });
});

describe("what the terminal shows, as text", () => {
    it("is the rows of its window: where xterm.js keeps rows above the window, those are not the screen", async () => {
        // (Not the page's terminal: one with rows kept above its window, to tell the window from the top of what is kept.)
        const { term, write } = terminal(10, 3, 5);
        await write("one\r\ntwo\r\nthree\r\nfour\r\nfive");
        expect(shown(term)).toBe("three\nfour\nfive");
    });
});
