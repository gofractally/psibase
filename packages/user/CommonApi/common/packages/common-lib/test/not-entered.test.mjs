// "NOT ENTERED", AS A PAGE READS IT (src/client-plugin.ts, `notEntered`).
//
// The supervisor's host answers a page's call that could not be sent because an app is not signed in as the account
// in this browser with the code `not-entered`, one sentence, and beside them WHICH app and WHICH account in fields
// of their own (Supervisor ui/src/host/host.ts). So that a page reads the fields and never a sentence: the reply's
// field is put on the error the call rejects with, only where it is one in form, and `notEntered(error)` gives it
// back; for every other failure it gives null.
//
// Runs on Node's built-in TypeScript support, against a page made of the few things the library touches (the page of
// client-plugin-frame.test.mjs, at its own address, with the supervisor's host-only frame).
import assert from "node:assert/strict";
import { register } from "node:module";
import { mock, test } from "node:test";

register(
    `data:text/javascript,${encodeURIComponent(`
        import { readFile } from "node:fs/promises";
        import { stripTypeScriptTypes } from "node:module";
        const standIn = (code) => "data:text/javascript," + encodeURIComponent(code);
        // THE OLDER SUPERVISOR (src/supervisor.ts) is a frame of the supervisor's and everything that loads it: not used here.
        const OLDER = standIn("export const supervisorInUse = () => false; export const getSupervisor = () => { throw new Error('the older supervisor is not asked for here'); };");
        // (Where another app of this network is: one function of a file that brings the key library with it.)
        const RPC = standIn("export const siblingUrl = (_base, app) => { const at = globalThis.window.location; return at.protocol + '//' + app + '.' + at.host.slice(at.host.indexOf('.') + 1); };");
        export async function resolve(specifier, context, next) {
            const from = context.parentURL ?? "";
            if (from.includes("/src/client-plugin.ts")) {
                if (specifier === "./supervisor") return { url: OLDER, shortCircuit: true };
                if (specifier === "./rpc") return { url: RPC, shortCircuit: true };
            }
            // (The library's files name each other as the bundler finds them: without the ending.)
            if (from.includes("/src/") && specifier.startsWith("./") && !specifier.endsWith(".ts")) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
        // (client-plugin.ts declares an error's members in its constructor's parameters: more than Node takes out by
        // itself, so that one file is handed to Node's own transform.)
        export async function load(url, context, next) {
            if (!url.includes("/src/client-plugin.ts")) return next(url, context);
            return { format: "module", shortCircuit: true, source: stripTypeScriptTypes(await readFile(new URL(url), "utf8"), { mode: "transform" }) };
        }
    `)}`,
);

const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } = await import("../src/messaging/client-plugin.ts");

const NETWORK = "psibase.example:8443";
const ORIGIN = `https://files.${NETWORK}`;
const SUPERVISOR = `https://supervisor.${NETWORK}`;
/** The host's own sentence for it (Supervisor ui/src/host/host.ts `notEnteredWords`): shown as it is, never read. */
const SENTENCE = "Not sent. files is not signed in as alice in this browser.";
const FIELDS = { app: "files", account: "alice", why: "page" };

const store = (kept = {}) => ({
    getItem: (k) => (k in kept ? kept[k] : null),
    setItem: (k, v) => void (kept[k] = String(v)),
    removeItem: (k) => void delete kept[k],
});

const listeners = () => {
    const held = new Map();
    return {
        addEventListener: (type, fn) => held.set(fn, type),
        removeEventListener: (type, fn) => void (held.get(fn) === type && held.delete(fn)),
        fire: (type, event = {}) => {
            for (const [fn, t] of [...held]) if (t === type) fn(event);
        },
    };
};

/** Lets what was started run as far as it can without a timer. */
const settle = async () => {
    for (let i = 0; i < 40; i++) await Promise.resolve();
};

let pages = 0;
/** A page of Files' at its own address, with its client plugin open through the supervisor's host-only frame, and the library loaded into it afresh. */
const page = async () => {
    const win = listeners();
    const doc = listeners();
    /** The frames the library made, in order. */
    const made = [];
    const frame = () => {
        const element = { ...listeners(), tagName: "IFRAME", style: {}, dataset: {}, posted: [] };
        element.contentWindow = { postMessage: (data, to) => element.posted.push([data, to]) };
        element.remove = () => void (element.removed = true);
        return element;
    };
    Object.assign(win, {
        location: { origin: ORIGIN, protocol: "https:", host: `files.${NETWORK}`, hostname: "files.psibase.example", pathname: "/", search: "", hash: "", ancestorOrigins: [] },
        crypto: { randomUUID: () => "this-page" },
        history: { pushState: () => undefined, replaceState: () => undefined },
        sessionStorage: store(),
        localStorage: store(),
    });
    win.parent = win;
    win.top = win;
    Object.assign(doc, {
        visibilityState: "visible",
        readyState: "complete",
        title: "Files",
        adoptedStyleSheets: [],
        documentElement: { dataset: {}, scrollHeight: 0 },
        querySelector: () => null,
        getElementById: () => null,
        createElement: () => frame(),
        body: { appendChild: (element) => (made.push(element), element) },
    });
    globalThis.window = win;
    globalThis.document = doc;
    const { clientPlugin, notEntered } = await import(`../src/client-plugin.ts?page=${++pages}`);
    const plugin = clientPlugin();
    // The host-only frame the library made says it is ready, as that frame does when its script starts.
    win.fire("message", { origin: SUPERVISOR, source: made[0].contentWindow, data: { type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: ["session", "accounts", "live"] } });
    await settle();
    /** The page calls its plugin, and the supervisor's frame answers that call with `answer` (the members of a reply beside its kind and id). How the call ended: its result, or the error it rejected with. */
    const called = async (answer) => {
        const ended = plugin.call("publish", { path: "/index.html" }).then(
            (value) => ({ value }),
            (error) => ({ error }),
        );
        await settle();
        const asked = made[0].posted.map(([m]) => m).filter((m) => m?.type === CLIENT_PLUGIN_REQUEST && m.action === "call").at(-1);
        win.fire("message", { origin: SUPERVISOR, source: made[0].contentWindow, data: { type: CLIENT_PLUGIN_MESSAGE, channel: asked.channel, payload: { kind: "reply", id: asked.id, ...answer } } });
        return ended;
    };
    return { called, notEntered };
};

/** (No timer runs by itself in these.) */
const timed = (name, run) =>
    test(name, async () => {
        mock.timers.enable({ apis: ["setTimeout"] });
        try {
            await run();
        } finally {
            mock.timers.reset();
        }
    });

timed("the reply's field reaches the page's error, beside the code and the host's sentence, and the reader gives it back: each of the three `why`", async () => {
    const p = await page();
    for (const fields of [FIELDS, { app: "tokens", account: "alice", why: "joined" }, { app: "home", account: "1alice-2", why: "standing" }]) {
        const { error } = await p.called({ ok: false, source: "host", code: "not-entered", message: SENTENCE, notEntered: fields });
        // FAULT: the reply's field is not put on the error: the page has the sentence alone, and reads the names out of it.
        assert.deepEqual([p.notEntered(error), error.source, error.code, error.message], [fields, "host", "not-entered", SENTENCE], "the reader gives the fields back, of the host's error with its code and sentence as they came");
    }
});

timed("only the three members are taken: what else stands beside them in the reply is left out", async () => {
    const p = await page();
    const { error } = await p.called({ ok: false, source: "host", code: "not-entered", message: SENTENCE, notEntered: { ...FIELDS, hop: "x", enter: "https://elsewhere.example/" } });
    // FAULT: the field is handed to the page as it came, with whatever a later host puts beside the three.
    assert.deepEqual(p.notEntered(error), FIELDS);
});

timed("a malformed field is none: the error is the host's as it came, and the reader gives null", async () => {
    const p = await page();
    const malformed = [
        { app: "files", account: "alice", why: "signed-out" },
        { app: "files", account: "alice" },
        { app: 7, account: "alice", why: "page" },
        { app: "files", account: null, why: "page" },
        { account: "alice", why: "page" },
        "files",
        ["files", "alice", "page"],
        null,
    ];
    for (const said of malformed) {
        const { error } = await p.called({ ok: false, source: "host", code: "not-entered", message: SENTENCE, notEntered: said });
        // FAULT: whatever stands in the member is put on the error, and a page reads `app` of something that has none.
        assert.deepEqual([p.notEntered(error), error.source, error.code, error.message], [null, "host", "not-entered", SENTENCE], `${JSON.stringify(said)} is no field`);
    }
});

timed("null for a call's failure that has no such field: the host's for another reason, and a plugin's own whose text is the check's sentence", async () => {
    const p = await page();
    for (const answer of [
        { ok: false, source: "host", code: "key-needed", message: "Not sent. Use your passkey for alice on this device, then do it again." },
        { ok: false, source: "plugin", message: "not-signed-in: files is not entered as alice in this browser" },
    ]) {
        const { error } = await p.called(answer);
        // FAULT: the reader hands back whatever the member is: `undefined` where a page was promised null.
        assert.equal(p.notEntered(error), null, answer.message);
    }
});

timed("null for what is no error of a call, whatever members it has: an error some other code made is not read as the host's word", async () => {
    const p = await page();
    // FAULT: the reader takes the member of anything that has one.
    for (const not of [Object.assign(new Error(SENTENCE), { notEntered: FIELDS }), { notEntered: FIELDS }, undefined, null]) assert.equal(p.notEntered(not), null);
});
