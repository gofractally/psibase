// The web terminal: `clpsi` in a page (gofractally/psibase#2439).
//
// What is here is what a terminal is to clpsi: a screen to write to, keys
// and a pointer to hear, and the things only this place has: the
// supervisor's frame (through which every view reaches its own app's
// plugin, and which alone holds the session and has transactions signed),
// the browser's rounds of signing in, and the browser's file chooser.
// Everything a person sees is composed by `cli-host.wasm`, which is
// clpsi's own screen code; every app's screen is drawn by that app's own
// `/cli/cli.wasm`, the file clpsi runs.
import { type Scheme, account, dock, preferences } from "@psibase/common-lib/account";
import { WebglAddon } from "@xterm/addon-webgl";
import { type ITheme, Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";

import { Files, type FromChooser } from "./files";
import { cellAt, keyOf, keysOfText } from "./keys";
import { CANDIDATES } from "./apps";
import { type Channel, connect, rootHost, waitsForDock } from "./link";
import { fromHex, startModule, toHex } from "./module";
import { ENTER, shown } from "./screen";
import { type Cmd, type Input, startShell } from "./shell";
import { startWakes } from "./wakes";

/** Numbers for the host's questions about files, apart from the shell's own. */
const HOST_ASK = 1 << 30;

const log = (line: string) => console.debug(`cli: ${line}`);

// The terminal's colours, one set for each scheme the user can choose (`preferences.scheme`). Every colour is
// readable (4.5:1) on its scheme's background but `black`, which is the ground-like one in both: what is written
// ON a coloured cell (a chosen tab is black on cyan). `white` is likewise the text-like one: dark in the light set.
const THEMES: Record<Scheme, ITheme> = {
    dark: {
        background: "#101014", foreground: "#e4e4ea", cursor: "#e4e4ea", cursorAccent: "#101014",
        selectionBackground: "#2f4a7a", selectionForeground: "#ffffff",
        black: "#1c1c24", red: "#f0717e", green: "#4fd08f", yellow: "#e6b450",
        blue: "#6ea8fe", magenta: "#c792ea", cyan: "#4cc9d8", white: "#c8c8d2",
        brightBlack: "#8b8b99", brightRed: "#ff8f9a", brightGreen: "#7ee2a8", brightYellow: "#f5d277",
        brightBlue: "#9cc2ff", brightMagenta: "#dcb2f5", brightCyan: "#86e1ec", brightWhite: "#ffffff",
    },
    light: {
        background: "#fbfbfd", foreground: "#1c1c22", cursor: "#1c1c22", cursorAccent: "#fbfbfd",
        selectionBackground: "#b6d0fb", selectionForeground: "#101014",
        black: "#eeeef2", red: "#b4232f", green: "#0b6e43", yellow: "#855400",
        blue: "#1a56c4", magenta: "#8b3fb8", cyan: "#0a6c7e", white: "#44444f",
        brightBlack: "#666672", brightRed: "#cc2f45", brightGreen: "#0d7f4d", brightYellow: "#946200",
        brightBlue: "#2a66dc", brightMagenta: "#9a46cc", brightCyan: "#0b7d92", brightWhite: "#101014",
    },
};

const start = async () => {
    const container = document.getElementById("terminal")!;
    const term = new Terminal({
        fontFamily: 'ui-monospace, "SF Mono", Menlo, Consolas, "DejaVu Sans Mono", monospace',
        fontSize: 14,
        cursorBlink: true,
        disableStdin: true,
        scrollback: 0,
        allowProposedApi: true,
        // A colour a view names by its own numbers (not one of the sixteen) is still held readable on its ground.
        minimumContrastRatio: 4.5,
        theme: THEMES[preferences.scheme],
    });
    // The user chose another appearance, or the device changed: the same screen, in the other set.
    preferences.subscribe((_, scheme) => (term.options.theme = THEMES[scheme]));
    term.open(container);
    try {
        term.loadAddon(new WebglAddon());
    } catch (e) {
        // A browser without WebGL draws with the terminal's own renderer.
        log(`no WebGL here: ${String((e as Error)?.message ?? e)}`);
    }
    // How many cells fit: from the size the terminal itself gives a cell.
    const cell = () => {
        const dims = (term as unknown as { _core: { _renderService: { dimensions: { css: { cell: { width: number; height: number } } } } } })._core._renderService.dimensions.css.cell;
        return dims.width > 0 && dims.height > 0 ? dims : { width: 8.4, height: 17 };
    };
    const fit = () => {
        const { width, height } = cell();
        const cols = Math.max(20, Math.floor((container.clientWidth - 12) / width));
        const rows = Math.max(5, Math.floor((container.clientHeight - 12) / height));
        if (cols !== term.cols || rows !== term.rows) term.resize(cols, rows);
        return { cols, rows };
    };
    fit();
    // The alternate screen before anything is drawn (screen.ts `ENTER`): there a change of size wraps nothing again.
    term.write(`${ENTER}\x1b[2;3Hstarting…`);

    // For a test, and for anybody who wants the screen as text: what the terminal shows now.
    const hooks = { text: () => shown(term), cols: () => term.cols, ready: false, views: {} as Record<string, string>, flushed: Promise.resolve() };
    (window as unknown as { __cli: typeof hooks }).__cli = hooks;

    // IN THE DOCK the supervisor is the dock's one frame, and this page reaches it through the dock (link.ts).
    // Whether this page is in the dock, and whether the dock carries, is the page library's to say (dock.ts).
    const hello = await dock.ready;
    const [who, link, wasm] = await Promise.all([
        account.ready,
        connect(document, window, window.location, hello?.supervisor === true).catch((e) => e as Error),
        fetch("/cli-host.wasm").then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`cli-host.wasm: ${r.status}`)))),
    ]);
    // IN THE DOCK and not entered as the dock's account: the dock says so over this page and has the press for it
    // (link.ts `waitsForDock`). Nothing is started as nobody.
    if (waitsForDock(hello, who)) {
        term.write(`\x1b[2J\x1b[2;3HThe terminal is not open as ${hello?.account} yet.`);
        return;
    }
    // Nobody is signed in to this app, and the browser is signed in to the network: entered with no question (the page loads again).
    if (who === null) account.enterQuietly();
    if (link instanceof Error) {
        term.write(`\x1b[2J\x1b[2;3H\x1b[33mclpsi: ${link.message}.\x1b[0m`);
        return;
    }
    const user = who ?? "";
    const shell = await startShell(wasm, log);

    const chain = await fetch("/common/chainid").then((r) => (r.ok ? r.text() : "")).then((t) => t.trim().replace(/^"|"$/g, ""), () => "");
    // The terminal page's own channel: the frame's own answers, and which apps have a view.
    const own = link.open(undefined, {});
    const [accounts, views] = await Promise.all([
        own.ask("accounts").then((a) => (Array.isArray(a?.accounts) ? (a.accounts as unknown[]).filter((n): n is string => typeof n === "string") : [])),
        own.ask("views", { apps: CANDIDATES }).then((a) => (Array.isArray(a?.apps) ? (a.apps as string[]) : [])),
    ]);

    const channels = new Map<string, Channel>();
    const files = new Files((name, parts) => {
        const url = URL.createObjectURL(new Blob(parts as BlobPart[]));
        const a = document.createElement("a");
        a.href = url;
        a.download = name;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
    });
    /** The host's questions about files that the user has not answered yet: the channel to answer on, by the shell's number. */
    const picks = new Map<number, { channel: Channel; id: number; folder: boolean; many: boolean }>();
    /** The host's question that is open on the terminal now, if one is. */
    let asking: number | undefined;

    const feed = (event: Input) => {
        const outcome = shell.input(event);
        if (outcome.ansi) hooks.flushed = new Promise((done) => term.write(outcome.ansi, done));
        for (const cmd of outcome.cmds) run(cmd);
    };

    // A VIEW'S ONE TIMER (wakes.ts): set when the shell says a view asked for it, and the shell is told when it comes.
    const wakes = startWakes((app, id) => feed({ t: "tick", app, id }));

    const chooser = (id: number, many: boolean) => {
        const input = document.createElement("input");
        input.type = "file";
        input.id = "file-chooser";
        input.multiple = many;
        // A whole folder (what an app asks for when only a folder will do): each file comes with where it is beneath it.
        if (picks.get(id)?.folder) input.webkitdirectory = true;
        const done = (list: FromChooser[]) => {
            input.remove();
            const pick = picks.get(id);
            if (pick) {
                picks.delete(id);
                return pick.channel.answer(pick.id, true, JSON.stringify(files.add(list)));
            }
            // A view's own request for one file's bytes (`term.file`).
            const file = list[0];
            if (!file) return feed({ t: "file", id, ok: false, text: "declined: no file was chosen" });
            void file
                .slice(0, file.size)
                .arrayBuffer()
                .then(
                    (bytes) => feed({ t: "file", id, ok: true, text: toHex(new Uint8Array(bytes)) }),
                    (e) => feed({ t: "file", id, ok: false, text: `host: the file could not be read: ${String((e as Error)?.message ?? e)}` }),
                );
        };
        input.addEventListener("change", () => done([...(input.files ?? [])]));
        input.addEventListener("cancel", () => done([]));
        document.body.appendChild(input);
        // (A test puts its files here instead of the chooser a person would see.)
        (window as unknown as { __cliChooser?: HTMLInputElement }).__cliChooser = input;
        input.click();
    };

    const load = (app: string) => {
        let channel = channels.get(app);
        if (!channel) {
            channel = link.open(app, {
                state: (s) => feed({ t: "state", app, kind: s.status, text: s.reason, user: s.user }),
                reply: (id, ok, text) => feed({ t: "reply", id, ok, text }),
                event: (name, json) => feed({ t: "event", app, name, text: json }),
                present: (route, request) => feed({ t: "present", app, name: route, text: request }),
                live: (id, { block, pending, followed, answer }) => feed({ t: "live", id, block, pending, followed, text: toHex(answer) }),
                liveEnd: (id, why) => feed({ t: "live_end", id, ok: why === undefined, text: why ?? "" }),
                ask: (id, method, json) => {
                    const mine = channels.get(app)!;
                    const args = JSON.parse(json);
                    if (method === "pick_files") {
                        const local = HOST_ASK + id;
                        picks.set(local, { channel: mine, id, folder: args.folders === true && args.multiple !== true, many: args.multiple === true });
                        asking = local;
                        return feed({ t: "pick", app, id: local, ok: args.multiple === true });
                    }
                    if (method === "save_file") return mine.answer(id, true, JSON.stringify([files.keep(String(args.name ?? ""))]));
                    void files.serve(method, args).then(
                        (answer) => mine.answer(id, true, answer),
                        (e) => mine.answer(id, false, String((e as Error)?.message ?? e)),
                    );
                },
            });
            channels.set(app, channel);
        }
        void channel.ask("view-module").then(async (answer) => {
            if (!answer || answer.ok !== true) return feed({ t: "failed", app, text: String(answer?.message ?? "the network's supervisor did not answer") });
            try {
                const bytes = answer.wasm as Uint8Array;
                // Which file this is: what a test compares with the file clpsi loads.
                hooks.views[app] = toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource)));
                const view = await startModule(`${app}/view`, bytes, (line) => log(`[${app}/view] ${line}`));
                feed({ t: "loaded", app, member: shell.add(view), contract: view.contract, text: toHex(answer.schema as Uint8Array) });
            } catch (e) {
                feed({ t: "failed", app, text: String((e as Error)?.message ?? e) });
            }
        });
    };

    // Files dropped onto the terminal WHILE ITS QUESTION FOR FILES IS OPEN are what the user chose: the same
    // rule as the chooser (the user's own act, for the app the question names). At any other time a drop is
    // nothing: no app is given a file it did not ask for.
    container.addEventListener("dragover", (event) => event.preventDefault());
    container.addEventListener("drop", (event) => {
        event.preventDefault();
        const id = asking;
        const pick = id === undefined ? undefined : picks.get(id);
        const dropped = [...(event.dataTransfer?.files ?? [])];
        if (id === undefined || !pick || pick.folder || dropped.length === 0) return;
        asking = undefined;
        picks.delete(id);
        feed({ t: "picked", id });
        pick.channel.answer(pick.id, true, JSON.stringify(files.add(pick.many ? dropped : dropped.slice(0, 1))));
    });

    const run = (cmd: Cmd) => {
        switch (cmd.c) {
            case "load":
                return load(cmd.app);
            case "call":
                return channels.get(cmd.app)?.call(cmd.id, cmd.method, cmd.args);
            case "live":
                return channels.get(cmd.app)?.live(cmd.id, fromHex(cmd.args));
            case "live_stop":
                return channels.get(cmd.app)?.liveStop(cmd.id);
            case "wake":
                return wakes.set(cmd.app, cmd.id, Number(cmd.args));
            case "wake_stop":
                return wakes.stop(cmd.app);
            case "choose":
                if (asking === cmd.id) asking = undefined;
                return chooser(cmd.id, cmd.args === "many");
            case "chosen_none": {
                if (asking === cmd.id) asking = undefined;
                const pick = picks.get(cmd.id);
                picks.delete(cmd.id);
                return pick?.channel.answer(pick.id, true, "[]");
            }
            case "sign_in":
                return void account.signIn({ path: cmd.app ? `/?open=${encodeURIComponent(cmd.app)}` : "/" });
            case "switch":
                return void account.switchTo(cmd.app);
            case "sign_out":
                return void account.signOut();
            case "quit":
                return window.location.assign(`${window.location.protocol}//${rootHost()}/`);
            case "reload": {
                // Who is signed in changed elsewhere: once, and not over and over.
                const at = Number(sessionStorage.getItem("cli.reloaded") ?? 0);
                if (Date.now() - at < 15_000) return log("the supervisor and this page do not agree on who is signed in");
                sessionStorage.setItem("cli.reloaded", String(Date.now()));
                // (In the dock the frame does not load itself again: the dock is asked to, common-lib `dock.reload`.)
                return void dock.reload().catch((e: unknown) => log(e instanceof Error ? e.message : String(e)));
            }
            default:
                return log(`an unknown command: ${cmd.c}`);
        }
    };

    const size = fit();
    const first = new URLSearchParams(window.location.search).get("open") ?? "";
    feed({ t: "start", user, network: rootHost(), chain, accounts, apps: views, app: first, ...size });
    hooks.ready = true;

    new ResizeObserver(() => feed({ t: "resize", ...fit() })).observe(container);

    // Heard first (capture): the terminal's element would otherwise take the press and say nothing of it.
    document.addEventListener("keydown", (event) => {
        const key = keyOf(event);
        if (!key) return;
        // Copying what is selected stays the browser's.
        if (key.ctrl && key.code === "c" && term.hasSelection()) return;
        event.preventDefault();
        // (The terminal's own key handling is off, `disableStdin`: nothing else is to act on this press.)
        event.stopPropagation();
        feed({ t: "key", ...key });
    }, true);
    document.addEventListener("paste", (event) => {
        for (const key of keysOfText(event.clipboardData?.getData("text") ?? "")) feed({ t: "key", ...key });
    });
    const pointer = (kind: string) => (event: MouseEvent) => {
        const screen = container.querySelector(".xterm-screen");
        const at = screen && cellAt(screen.getBoundingClientRect(), term.cols, term.rows, event.clientX, event.clientY);
        if (at) feed({ t: "mouse", kind, ...at });
    };
    container.addEventListener("mousedown", pointer("down"));
    container.addEventListener("mouseup", pointer("up"));
    container.addEventListener("wheel", (event) => pointer(event.deltaY < 0 ? "scroll-up" : "scroll-down")(event), { passive: true });
    term.focus();
};

void start();
