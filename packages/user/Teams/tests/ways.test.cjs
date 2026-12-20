// Where the page is and what it then does; what a refusal says (site/js/ways.js); and the data layer acting on
// it (site/js/data.js, run here against a library that records what was asked of it).
//   node --test tests/ways.test.cjs      (./build.sh test runs it)
const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const vm = require("node:vm");
const ways = require("../site/js/ways.js");

test("only in Home's frame, with Home carrying, is anything asked", () => {
    assert.deepEqual(ways.where(true, { account: "alice", supervisor: true }), { go: true });
    assert.deepEqual(ways.where(false, { account: "alice", supervisor: true }), { ask: true, account: "alice" });
    for (const hello of [null, { account: null, supervisor: false }, { account: "alice", supervisor: false }, { account: "alice" }]) {
        const at = ways.where(false, hello);
        assert.equal(at.ask, undefined, JSON.stringify(hello));
        assert.equal(at.go, undefined, JSON.stringify(hello));
        assert.ok(at.sentence.endsWith("."), JSON.stringify(hello));
    }
    assert.equal(ways.where(false, null).sentence, "Teams opens inside Home.");
    assert.equal(ways.where(false, { account: null, supervisor: false }).sentence, "Sign in to Home to use Teams.");
    assert.equal(ways.where(false, { account: "alice", supervisor: false }).sentence, "Teams cannot reach your keys in this browser yet.");
});

test("a refusal is a sentence, and what the machinery said is kept for Details", () => {
    assert.deepEqual(ways.refusal("vault-apart: this browser keeps your vault apart from this page: this app's keys cannot be used here"), {
        message: "Teams cannot reach your keys in this browser yet.",
        detail: "this browser keeps your vault apart from this page: this app's keys cannot be used here",
    });
    assert.equal(ways.refusal("vault-locked: your vault is locked on this device: open it with your passkey").message, "Your keys are locked on this device. Unlock them in Home, then try again.");
    // A kind is taken off; a plugin's own sentence with a colon in it is left whole.
    assert.deepEqual(ways.refusal("declined: you said no"), { message: "you said no" });
    assert.deepEqual(ways.refusal("bob: not an account"), { message: "bob: not an account" });
    // Words that only resemble the vault's are not the vault's refusal.
    assert.deepEqual(ways.refusal("this browser keeps your vault apart"), { message: "this browser keeps your vault apart" });
});

test("the kinds are the runtime's own list", () => {
    const source = readFileSync(join(__dirname, "../../../../rust/psibase_client_plugin/src/lib.rs"), "utf8");
    // The runtime's module of kinds, whole: from its head to the brace that closes it.
    const from = source.indexOf("pub mod kind {");
    const mod = source.slice(from, source.indexOf("\n}\n", from));
    // Every kind the module declares, by its name; and the names its own list (`ALL`) holds.
    const declared = Object.fromEntries([...mod.matchAll(/pub const ([A-Z_]+): &str = "([^"]*)";/g)].map((m) => [m[1], m[2]]));
    const list = mod.slice(mod.indexOf("pub const ALL"));
    const listed = [...list.slice(0, list.indexOf("];")).matchAll(/^\s+([A-Z_]+),$/gm)].map((m) => m[1]);
    // THE LIST WAS READ WHOLE, AND IT IS THE RUNTIME'S: every name in it is a kind the module declares, and the
    // module declares no kind beside them but the one a failure travels WITHOUT (a plugin's own sentence has no
    // kind in front of it; `parts` gives it this name).
    assert.deepEqual(listed.filter((name) => !(name in declared)), []);
    assert.deepEqual(Object.keys(declared).filter((name) => !listed.includes(name)), ["PLUGIN"]);
    assert.equal(ways.parts("a sentence of a plugin's own").kind, declared.PLUGIN);
    // The page knows exactly those.
    assert.deepEqual([...ways.KINDS].sort(), listed.map((name) => declared[name]).sort());
});

// ---- the data layer, on a library that records ----
const layer = readFileSync(join(__dirname, "../site/js/data.js"), "utf8");
const run = async ({ top, hello, answer, page }) => {
    // (`said`: each call with what it was given. `kept`: every name the device's own store was asked for or given.
    // `shown`: whether the page is shown to the person, and `visibility`: who the layer asked to be told when that changes.)
    const asked = { plugins: 0, calls: [], said: [], replaced: [], presented: 0, every: 0, frames: 0, kept: [], shown: true, visibility: [] };
    const plugin = {
        call: async (method, args) => (asked.calls.push(method), asked.said.push([method, JSON.parse(JSON.stringify(args || {}))]), answer ? answer(method, args) : {}),
        on() {},
        onSession() {},
    };
    const library = {
        account: { ready: Promise.resolve(hello ? hello.account : null) },
        clientPlugin: () => (asked.plugins++, plugin),
        dock: {
            ready: Promise.resolve(hello),
            peer: { onMessage() {}, present: async () => void asked.presented++, isPresent: async () => false, send: async () => {} },
            every: () => void asked.every++,
            visible: () => asked.shown,
            onVisibility: (handler) => void asked.visibility.push(handler),
        },
        onlyInHome: () => (top ? (asked.replaced.push("to Home"), true) : false),
        quietField: (input) => input,
    };
    const window = { TeamsWays: ways };
    const context = vm.createContext({
        window,
        __library: library,
        location: { pathname: "/", search: "?open=dev", hash: "#x", replace: (to) => asked.replaced.push(to) },
        localStorage: { getItem: (name) => (asked.kept.push(name), null), setItem: (name) => void asked.kept.push(name), removeItem: (name) => void asked.kept.push(name), length: 0, key: () => null },
        // (`page`: the page's own element, `#app`, and the browser's frames, for a test that holds what waits for a picture.)
        document: { createElement: () => (asked.frames++, {}), ...(page ? { getElementById: (id) => (id === "app" ? page.app : null) } : {}) },
        ...(page ? { requestAnimationFrame: page.frame } : {}),
        URL,
        Blob,
    });
    const at = layer.indexOf('from "/common/common-lib.js";');
    assert.ok(at > 0 && layer.indexOf("import ", at) < 0, "the layer has one import, the library");
    vm.runInContext(`(async () => {${layer.replace(/^import (\{[^}]+\}) from "\/common\/common-lib\.js";$/m, "const $1 = __library;")}\n})()`, context);
    await new Promise((resolve) => setImmediate(resolve));
    return { asked, data: window.TeamsData };
};

test("in Home with Home carrying: the plugin is made once and the calls go to it", async () => {
    const { asked, data } = await run({ top: false, hello: { account: "alice", supervisor: true }, answer: (method) => (method === "session" ? { account: "alice", name: "Alice" } : []) });
    assert.deepEqual(await data.start(), { ask: true, account: "alice" });
    assert.deepEqual(await data.session(), { account: "alice", name: "Alice" });
    assert.deepEqual(await data.teams(), []);
    assert.deepEqual([asked.plugins, asked.calls, asked.replaced, asked.presented, asked.every, asked.frames], [1, ["session", "teams"], [], 1, 1, 0]);
});

test("where Home does not carry, no plugin is made, nothing is said to the dock, and a call is refused in a sentence", async () => {
    for (const hello of [null, { account: null, supervisor: false }, { account: "alice", supervisor: false }]) {
        const { asked, data } = await run({ top: false, hello });
        const at = await data.start();
        assert.equal(at.ask, undefined);
        await assert.rejects(data.createTeam("Probe"), { message: at.sentence });
        assert.deepEqual([asked.plugins, asked.calls, asked.presented, asked.every, asked.frames], [0, [], 0, 0, 0], JSON.stringify(hello));
    }
});

test("at its own address the tab is handed to Home by the library's one hand-over (common-lib test/dock.test.mjs has the address), and nothing is asked", async () => {
    const { asked } = await run({ top: true, hello: null });
    assert.deepEqual([asked.replaced, asked.plugins, asked.calls, asked.frames], [["to Home"], 0, [], 0]);
});

test("the vault's refusal, carried back by Home, is the plain sentence with the vault's words under Details", async () => {
    const { data } = await run({
        top: false,
        hello: { account: "alice", supervisor: true },
        answer: () => Promise.reject(new Error("vault-apart: this browser keeps your vault apart from this page: this app's keys cannot be used here")),
    });
    await assert.rejects(data.createTeam("Probe"), { message: "Teams cannot reach your keys in this browser yet.", detail: "this browser keeps your vault apart from this page: this app's keys cannot be used here" });
});

test("a team is answered without its names, which are asked for only after the page has drawn, and a name that comes tells the page to read again", async () => {
    // The page as the layer sees it: `#app`, busy until its first picture; frames that a test lets pass one at a time.
    const frames = [];
    const page = { busy: true, app: { hasAttribute: (name) => name === "aria-busy" && page.busy }, frame: (f) => void frames.push(f) };
    const pass = async (n) => {
        for (let i = 0; i < n; i++) {
            frames.splice(0).forEach((f) => f());
            await new Promise((resolve) => setImmediate(resolve));
        }
    };
    // Profiles' question is on screen and nobody has answered it: the names read does not come back.
    let answerNames = null;
    const team = { id: "t1", name: "Fractally", people: [{ account: "alice", name: "alice" }, { account: "bob", name: "bob" }], channels: [{ id: "general", name: "general", about: "" }], direct: ["bob"], unread_from: [] };
    const answer = (method) => (method === "names" ? new Promise((resolve, reject) => (answerNames = { resolve, reject })) : method === "session" ? { account: "alice", name: "alice" } : method === "teams" ? [{ id: "t1", name: "Fractally" }] : method === "team" ? team : []);
    const { asked, data } = await run({ top: false, hello: { account: "alice", supervisor: true }, answer, page });
    const told = [];
    data.on("changed", (detail) => told.push(detail.team));
    const soon = (promise) => Promise.race([promise, new Promise((_, reject) => setTimeout(() => reject(new Error("waited for the names")), 500))]);

    assert.deepEqual(await soon(data.session()), { account: "alice", name: "alice" });
    assert.deepEqual(await soon(data.teams()), [{ id: "t1", name: "Fractally" }]);
    const drawn = await soon(data.team("t1"));
    // People by their accounts, and nothing asked of Profiles while the page has no picture, however many frames pass.
    assert.deepEqual(drawn.people.map((p) => p.name), ["alice", "bob"]);
    await pass(5);
    assert.ok(!asked.calls.includes("names"), `asked before the first picture: ${asked.calls}`);
    // The first picture is drawn: the names are asked for once, and a second look at the team asks no second time.
    page.busy = false;
    await pass(5);
    await soon(data.team("t1"));
    await pass(5);
    assert.equal(asked.calls.filter((method) => method === "names").length, 1);
    assert.deepEqual(told, []);
    // The person allows it, and a name came: the page is told to read the team again.
    answerNames.resolve(true);
    await pass(2);
    assert.deepEqual(told, ["t1"]);
    // A read that brings no new name tells nothing.
    await soon(data.team("t1"));
    await pass(5);
    answerNames.resolve(false);
    await pass(2);
    assert.deepEqual([asked.calls.filter((method) => method === "names").length, told], [2, ["t1"]]);
    // The person said no: nobody is asked again while the page is open, and the team is still answered.
    await soon(data.team("t1"));
    await pass(5);
    answerNames.reject(new Error("declined: you said no"));
    await pass(2);
    assert.deepEqual((await soon(data.team("t1"))).people.map((p) => p.name), ["alice", "bob"]);
    await pass(5);
    assert.deepEqual([asked.calls.filter((method) => method === "names").length, told], [3, ["t1"]]);
});

// ---- how far the person has read: the plugin's, and nowhere else ----
// (Each is played twice: signed in under a name that fits an account number with a teammate whose name does, and
// under one that does not with a teammate whose name does not.)
for (const [me, mate] of [["alice-4821", "bobby-7302"], ["alexandra-whitfield-4821", "bartholomew-quince-7302"]]) {
    const fractally = { id: "t1", name: "Fractally", people: [{ account: me, name: me }, { account: mate, name: mate }], channels: [{ id: "general", name: "general", about: "" }, { id: "dev", name: "dev", about: "" }], direct: [mate], unread_from: [] };
    const line = (id, author) => ({ id, author, at_ms: 1_800_000_000_000, text: id, edited: false, mentions: [], pictures: [], reactions: [], parent: "", also: false, saved: false, thread_count: 0, thread_last_ms: 0, thread_people: [], history_days: null });
    const teamsPlugin = (more) => (method, args) => {
        const said = more && more(method, args);
        if (said !== undefined) return said;
        if (method === "session") return { account: me, name: me };
        if (method === "team") return fractally;
        if (method === "unread") return [{ conversation: "dev", count: 3 }, { conversation: `@${mate}`, count: 1 }];
        if (method === "lines") return args.conversation === "dev" ? [line("m1", mate), line("m2", me), line("m3", mate)] : [];
        if (method === "names") return false;
        return [];
    };

    test(`signed in as ${me}: how many messages wait in each conversation is the plugin's count: asked once for the team, and nothing of it is kept on the device`, async () => {
        const { asked, data } = await run({ top: false, hello: { account: me, supervisor: true }, answer: teamsPlugin() });
        await data.session();
        const team = await data.team("t1");
        assert.deepEqual(team.channels.map((c) => [c.id, c.unread]), [["general", 0], ["dev", 3]]);
        assert.deepEqual(team.direct.map((d) => [d.id, d.unread]), [[`@${mate}`, 1]]);
        assert.deepEqual(asked.said.filter(([method]) => method === "unread" || method === "lines"), [["unread", { team: "t1" }]]);
        await data.lines("t1", "dev", true);
        // (What was typed and not sent is the one thing the page keeps: `teams-draft/...`.)
        assert.deepEqual(asked.kept.filter((name) => !name.startsWith("teams-draft/")), []);
    });

    test(`signed in as ${me}: the count of a team is not held up by a count that fails: its conversations are listed with none`, async () => {
        const { data } = await run({ top: false, hello: { account: me, supervisor: true }, answer: teamsPlugin((method) => (method === "unread" ? Promise.reject(new Error("host: not now")) : undefined)) });
        await data.session();
        assert.deepEqual((await data.team("t1")).channels.map((c) => [c.id, c.unread]), [["general", 0], ["dev", 0]]);
    });

    test(`signed in as ${me}: a conversation on screen is said to be seen as far as its newest line, before its lines are answered; one that is not drawn, or a page that is not shown, says nothing`, async () => {
        let read = null;
        const answer = teamsPlugin((method) => (method === "mark_read" ? new Promise((resolve, reject) => (read = { resolve, reject })) : undefined));
        const { asked, data } = await run({ top: false, hello: { account: me, supervisor: true }, answer });
        await data.session();
        const turn = () => new Promise((resolve) => setImmediate(resolve));
        // SHOWN: the newest line the page is given, whoever wrote it. The lines are not answered before the plugin
        // has taken it (the lists that follow count from it).
        let answered = null;
        void data.lines("t1", "dev", true).then((lines) => (answered = Array.from(lines, (l) => l.id)));
        await turn();
        assert.deepEqual(asked.said.filter(([method]) => method === "mark_read"), [["mark_read", { team: "t1", conversation: "dev", line: "m3" }]]);
        assert.equal(answered, null);
        read.resolve(true);
        await turn();
        assert.deepEqual(answered, ["m1", "m2", "m3"]);
        // The plugin could not take it: the lines are answered all the same.
        answered = null;
        void data.lines("t1", "dev", true).then((lines) => (answered = Array.from(lines, (l) => l.id)));
        await turn();
        read.reject(new Error("host: not now"));
        await turn();
        assert.deepEqual(answered, ["m1", "m2", "m3"]);
        // A conversation with nothing in it: nothing was seen.
        assert.equal((await data.lines("t1", "general", true)).length, 0);
        // NOT DRAWN (the page read them behind its lists, as a narrow screen does at its start): nobody has seen
        // them, whatever the page says of anything else.
        for (const drawn of [false, undefined]) assert.equal((await data.lines("t1", "dev", drawn)).length, 3);
        assert.equal(asked.said.filter(([method]) => method === "mark_read").length, 2);
        // NOT SHOWN (behind another app, or the tab is not in front): the lines are read, and nobody has seen them.
        asked.shown = false;
        assert.equal((await data.lines("t1", "dev", true)).length, 3);
        assert.equal(asked.said.filter(([method]) => method === "mark_read").length, 2);
    });

    test(`signed in as ${me}: shown to the person again, the page is told to read what is on screen again`, async () => {
        const { asked, data } = await run({ top: false, hello: { account: me, supervisor: true }, answer: teamsPlugin() });
        const told = [];
        data.on("changed", (detail) => told.push(detail.team));
        await data.session();
        assert.equal(asked.visibility.length, 1);
        const [shownAgain] = asked.visibility;
        // (No team is on screen yet: there is nothing to read again.)
        shownAgain(true);
        assert.deepEqual(told, []);
        await data.team("t1");
        shownAgain(false);
        assert.deepEqual(told, []);
        shownAgain(true);
        assert.deepEqual(told, ["t1"]);
    });
}

// ---- a conversation's own place in the page ----
test("the page opens at the team and the conversation its address names, and never at a conversation of another team", () => {
    const teams = [{ id: "aa", name: "Garden" }, { id: "bb", name: "Orchard" }];
    const rows = [
        ["", { team: "aa", open: "" }],
        ["?open=dev", { team: "aa", open: "dev" }],
        ["?team=bb&open=plans", { team: "bb", open: "plans" }],
        ["?team=bb&open=@bobby-7302", { team: "bb", open: "@bobby-7302" }],
        ["?team=bb&open=@bartholomew-quince-7302", { team: "bb", open: "@bartholomew-quince-7302" }],
        ["?team=bb", { team: "bb", open: "" }],
        // A team the person is not in: their first team, and not the conversation that was asked for in the other.
        ["?team=cc&open=plans", { team: "aa", open: "" }],
    ];
    for (const [search, at] of rows) assert.deepEqual(ways.place(search, teams), at, search);
    assert.deepEqual(ways.place("?team=aa&open=plans", []), { team: "", open: "" });
});

test("a team opens in the conversation asked for where it has it, else in general, else in its first channel", () => {
    const team = { channels: [{ id: "dev", name: "dev" }, { id: "general", name: "general" }], direct: [{ id: "@bobby-7302" }, { id: "@bartholomew-quince-7302" }] };
    assert.equal(ways.opens(team, "dev"), "dev");
    for (const mate of ["@bobby-7302", "@bartholomew-quince-7302"]) assert.equal(ways.opens(team, mate), mate);
    for (const asked of ["", undefined, "plans", "@carol-5503"]) assert.equal(ways.opens(team, asked), "general", String(asked));
    assert.equal(ways.opens({ channels: [{ id: "dev", name: "dev" }], direct: [] }, ""), "dev");
    assert.equal(ways.opens({ channels: [], direct: [] }, "dev"), "");
});
