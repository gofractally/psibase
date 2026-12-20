// ONE MESSAGE ANOTHER MEMBER WROTE NEVER TAKES THE PAGE DOWN (gofractally/psibase#2838).
//
// The time on a message is the one its WRITER'S device wrote down, and nothing checks it on the way to the page.
// A time that is no date (2^64-1 milliseconds, say) made the browser's formatter throw while the page was drawn,
// and the page was blank for every member of the team. Here: what the page says of a time (site/js/rows.js), and
// what it draws of a conversation that holds such a message (site/js/app.js, run as it is: tests/page.cjs).
//
// THE FORM A TIME ARRIVES IN. The plugin's `at_ms` is a u64. What the page is handed is JSON made from it by the
// host (rust/psibase_broker, psio's I-JSON): a NUMBER up to 2^53-1 and TEXT beyond, so 2^64-1 arrives as the text
// "18446744073709551615" and 8640000000000001 (one millisecond past the last date there is) as a number. The data
// layer (site/js/data.js `lineOf`) makes `Number(...)` of either, and that is what the page draws from.
//
//   node --test tests/rows.test.cjs      (`node --test "tests/*.test.*"` runs it with the others; node 22.18 or
//   later: the two kinds of account name come from a TypeScript file of the tree)
const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { open, words } = require("./page.cjs");
// (Asked for where it is used: without the file, the tests that need it fail and the others still run.)
const rows = () => require("../site/js/rows.js");

const MIN = 60_000;
const HOUR = 60 * MIN;
/** 2^64-1 as the plugin's answer carries it (text), and what the data layer makes of it. */
const U64_MAX = "18446744073709551615";
/** One millisecond past the last date there is: as the plugin's answer carries it (a number). */
const PAST_THE_LAST = 8640000000000001;
/** What the data layer hands the page for a time the plugin answered (site/js/data.js `lineOf`). */
const handed = (at_ms) => Number(at_ms);
/** Times that are no date, each with what it is. The first four are what the data layer hands; the rest, whatever a layer might. */
const NO_DATE = [
    [handed(U64_MAX), "2^64-1, as the data layer hands the plugin's text"],
    [handed(PAST_THE_LAST), "one millisecond past the last date"],
    [-PAST_THE_LAST, "one millisecond before the first date"],
    [handed("x"), "text that is no number, as the data layer hands it (NaN)"],
    [handed(undefined), "no time at all, as the data layer hands it (NaN)"],
    [U64_MAX, "2^64-1 as text"],
    ["x", "text"],
    [null, "null"],
    [undefined, "nothing"],
    [Infinity, "infinity"],
    [{}, "an object"],
];
/** Times that are dates, however odd: each is said as the date it is. */
const DATES = [0, -1, -86_400_000, 946_684_800_000, 8640000000000000, -8640000000000000];
// The page's own two forms of a time, made again here: what a date must read as.
const clockOf = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const dayOf = new Intl.DateTimeFormat(undefined, { weekday: "long", month: "long", day: "numeric" });
/** Noon, `days` days before today, by the calendar (a day is not always 24 hours). */
const noon = (days) => {
    const at = new Date();
    at.setDate(at.getDate() - days);
    at.setHours(12, 0, 0, 0);
    return at.getTime();
};
const NEVER = /Invalid Date|NaN/;

test("the data layer still hands the page a time as Number(at_ms): what these tests hand it", () => {
    assert.match(readFileSync(join(__dirname, "..", "site", "js", "data.js"), "utf8"), /^ {4}at: Number\(line\.at_ms\),$/m);
});

test("the time of day: the formatter's words for a date, nothing for what is no date, and never a throw", () => {
    for (const [value, what] of NO_DATE) assert.equal(rows().clock(value), "", what);
    for (const ms of DATES) assert.equal(rows().clock(ms), clockOf.format(ms), String(ms));
});

test("the day line: Today, Yesterday, the date; nothing for what is no date, and never a throw", () => {
    for (const [value, what] of NO_DATE) assert.equal(rows().dayLabel(value), "", what);
    assert.equal(rows().dayLabel(Date.now()), "Today");
    assert.equal(rows().dayLabel(noon(1)), "Yesterday");
    assert.equal(rows().dayLabel(noon(9)), dayOf.format(noon(9)));
    for (const ms of DATES) assert.equal(rows().dayLabel(ms), dayOf.format(ms), String(ms));
});

test("how long ago: minutes, hours, days after the words that lead; nothing at all for what is no date", () => {
    for (const [value, what] of NO_DATE) {
        assert.equal(rows().ago(value), "", what);
        assert.equal(rows().ago(value, "Last reply "), "", `${what}, with words that lead`);
    }
    const now = Date.now();
    assert.equal(rows().ago(now - 5 * MIN), "5 min ago");
    assert.equal(rows().ago(now), "1 min ago");
    assert.equal(rows().ago(now - HOUR), "1 hour ago");
    assert.equal(rows().ago(now - 3 * HOUR), "3 hours ago");
    assert.equal(rows().ago(now - 24 * HOUR), "1 day ago");
    assert.equal(rows().ago(now - 72 * HOUR, " · "), " · 3 days ago");
    assert.equal(rows().ago(now - 5 * MIN, "Last reply "), "Last reply 5 min ago");
    for (const ms of DATES) assert.match(rows().ago(ms), /^\d+ (min|hours?|days?) ago$/, String(ms));
});

test("the day a line is under: one number for every time of a day, another for the next, none for what is no date", () => {
    for (const [value, what] of NO_DATE) assert.equal(rows().day(value), null, what);
    assert.equal(rows().day(noon(3)), rows().day(noon(3) + 5 * HOUR));
    assert.notEqual(rows().day(noon(3)), rows().day(noon(2)));
    assert.equal(typeof rows().day(0), "number");
});

test("written soon after: within five minutes, and never where either time is no date", () => {
    const at = noon(0);
    assert.equal(rows().soon(at, at + 4 * MIN), true);
    assert.equal(rows().soon(at, at + 5 * MIN), false);
    for (const [value, what] of NO_DATE) {
        assert.equal(rows().soon(value, at), false, `after ${what}`);
        assert.equal(rows().soon(at, value), false, `before ${what}`);
    }
});

// ---- the page, drawn ----

const BOBBY = "bobby-7302";
const CAROL = "carol-5503";
/**
 * WHO IS SIGNED IN: once with a name that is its number's text and once with one too long for that (hashed), as
 * the tree's own maker of names says them (packages/user/Tokens/ui/e2e/names.mjs).
 */
const signedIn = import("../../Tokens/ui/e2e/names.mjs").then((names) => [names.readableName("row"), names.hashedName("row")].map((name) => ({ name, kind: names.kindOf(name) })));
const each = (what, body) =>
    test(what, async (t) => {
        for (const { name, kind } of await signedIn) await t.test(`signed in as ${kind}`, () => body(name));
    });

let nextId = 1;
/** A message as the data layer hands it to the page. */
const line = (author, at, text, more) => Object.assign({ id: `m${nextId++}`, author, at, text, edited: false, mentions: [], reactions: [], pictures: [], parent: null, also: false, saved: false, thread: null, history: null }, more);
/**
 * A data layer that answers from a story: the person (`me`), one team "Garden Club" with the channels `general`
 * and `plans` and a direct conversation with bobby, and `lines`: each conversation's, by its id. `more` puts
 * anything else in its place (`teams`, `team`, `thread`, `threads`, `saved`, `drafts`).
 */
const layerOf = (me, lines, more) => {
    const people = [me, BOBBY, CAROL].map((account) => ({ account, name: account === BOBBY ? "Bobby Stone" : account === CAROL ? "Carol Reed" : "Me Myself", here: null }));
    const channel = (name) => ({ id: name, name, about: "", joined: true, members: people.map((p) => p.account), unread: 0, draft: false });
    const team = { id: "t1", name: "Garden Club", people, channels: [channel("general"), channel("plans")], direct: [{ id: `@${BOBBY}`, account: BOBBY, name: "Bobby Stone", here: null, unread: 0 }] };
    const handlers = {};
    return Object.assign(
        {
            sample: false,
            sent: [],
            start: async () => ({ ask: true }),
            field: (input) => input,
            on: (name, handler) => void (handlers[name] = handlers[name] || []).push(handler),
            tell: (name, detail) => (handlers[name] || []).forEach((handler) => handler(detail || {})),
            session: async () => ({ account: me, name: "Me Myself" }),
            teams: async () => [{ id: team.id, name: team.name }],
            team: async () => team,
            lines: async (_, conversation) => lines[conversation] || [],
            thread: async () => null,
            threads: async () => [],
            saved: async () => [],
            drafts: async () => [],
            draft: async () => "",
            setDraft: async () => undefined,
            async send(_, conversation, message) {
                this.sent.push([conversation, message.text]);
            },
        },
        more,
    );
};
const timesOf = (row) => row.querySelectorAll("time").map((time) => time.textContent);
/**
 * The rows of a pane's lines, in their order: a message as ["message", its writer's name ("" in a run), its time,
 * its words]; any other row as [its class, its words].
 */
const drawn = (page, pane) =>
    page.all(`${pane} .lines > div, ${pane} .lines > article, ${pane} .lines > p`).map((row) => (row.tagName === "article" ? ["message", row.querySelector("header b") ? words(row.querySelector("header b")) : "", timesOf(row).join(), words(row.querySelector("p"))] : [row.className, words(row)]));

each("a message whose time is no date, between two that have one: all three are drawn, it with its words and no time", async (me) => {
    for (const [at, what] of NO_DATE) {
        const [first, last] = [noon(0), noon(0) + 20 * MIN];
        const plans = [line(BOBBY, first, "Seeds are ordered."), line(CAROL, at, "Mine has an odd clock."), line(me, last, "Thank you both.")];
        const page = await open(layerOf(me, { plans }));
        await page.page.openConversation("plans");
        // (Nothing failed on the way: every row was drawn, none stood in for.)
        assert.deepEqual(page.failures, [], what);
        assert.doesNotMatch(page.root.textContent, NEVER, what);
        // One day line, above the first: the one in the middle has none of its own and the one after it is still under
        // Today. Each has its writer's name and its time; the one in the middle has the place for a time, with nothing in it.
        assert.deepEqual(
            drawn(page, ".main"),
            [
                ["day", "Today"],
                ["message", "Bobby Stone", clockOf.format(first), "Seeds are ordered."],
                ["message", "Carol Reed", "", "Mine has an odd clock."],
                ["message", "Me Myself", clockOf.format(last), "Thank you both."],
            ],
            what,
        );
        assert.deepEqual(page.all(".main .lines > article").map((row) => row.querySelectorAll("time").length), [1, 1, 1], what);
    }
});

each("a message whose time is no date, first in its conversation and last in it", async (me) => {
    const at = handed(U64_MAX);
    const [earlier, later] = [noon(1), noon(0)];
    const plans = [line(CAROL, at, "No clock, first."), line(BOBBY, earlier, "Yesterday's."), line(BOBBY, later, "Today's."), line(CAROL, at, "No clock, last.")];
    const page = await open(layerOf(me, { plans }));
    await page.page.openConversation("plans");
    assert.doesNotMatch(page.root.textContent, NEVER);
    // The first has no day line above it; each day begins where a message with a date begins it; the last stays under Today.
    assert.deepEqual(drawn(page, ".main"), [
        ["message", "Carol Reed", "", "No clock, first."],
        ["day", "Yesterday"],
        ["message", "Bobby Stone", clockOf.format(earlier), "Yesterday's."],
        ["day", "Today"],
        ["message", "Bobby Stone", clockOf.format(later), "Today's."],
        ["message", "Carol Reed", "", "No clock, last."],
    ]);
});

each("two by one person within minutes are drawn as one run; a time that is no date joins no run, before it or after", async (me) => {
    const start = noon(0);
    const plans = [line(BOBBY, start, "One."), line(BOBBY, start + MIN, "Two."), line(BOBBY, handed(U64_MAX), "No clock."), line(BOBBY, start + 2 * MIN, "Three."), line(BOBBY, start + 3 * MIN, "Four.")];
    const page = await open(layerOf(me, { plans }));
    await page.page.openConversation("plans");
    const lines = page.all(".main .lines > article");
    assert.deepEqual(lines.map((row) => row.classList.contains("compact")), [false, true, false, false, true]);
    // (A line of a run has its time at its side; the others beside the name.)
    assert.deepEqual(lines.map(timesOf), [[clockOf.format(start)], [clockOf.format(start + MIN)], [""], [clockOf.format(start + 2 * MIN)], [clockOf.format(start + 3 * MIN)]]);
});

each("a thread whose last answer has no date, and one that has: the count is said, and when only where there is a when", async (me) => {
    const at = noon(0);
    const plans = [line(BOBBY, at, "Which bed?", { thread: { count: 2, last: handed(U64_MAX), people: [CAROL] } }), line(BOBBY, at + HOUR, "And when?", { thread: { count: 1, last: Date.now() - 5 * MIN, people: [CAROL] } })];
    const page = await open(layerOf(me, { plans }));
    await page.page.openConversation("plans");
    assert.doesNotMatch(page.root.textContent, NEVER);
    const summaries = page.all(".main .thread-summary");
    assert.deepEqual(summaries.map((summary) => [words(summary.querySelector("b")), words(summary.children.at(-1))]), [["2 replies", ""], ["1 reply", "Last reply 5 min ago"]]);
});

each("the Threads list: a last answer with no date is listed with its words and no when", async (me) => {
    const root = line(BOBBY, noon(0), "Which bed?");
    const threads = [
        { conversation: "plans", root, last: line(CAROL, handed(U64_MAX), "The south one.") },
        { conversation: "plans", root: line(BOBBY, noon(0), "And when?"), last: line(CAROL, Date.now() - 2 * HOUR, "Saturday.") },
    ];
    const page = await open(layerOf(me, {}, { threads: async () => threads }));
    await page.page.openList("threads");
    assert.doesNotMatch(page.root.textContent, NEVER);
    const entries = page.all(".main .entries > li");
    assert.deepEqual(entries.map((entry) => words(entry.querySelector(".last"))), ["Carol Reed The south one.", "Carol Reed Saturday. · 2 hours ago"]);
    assert.deepEqual(entries.map((entry) => entry.querySelector(".last time").textContent), ["", " · 2 hours ago"]);
});

each("a thread's own pane: an answer with no date is drawn with its words and no time", async (me) => {
    const root = line(BOBBY, noon(0), "Which bed?");
    const replies = [line(CAROL, noon(0) + MIN, "The south one.", { parent: root.id }), line(CAROL, handed(U64_MAX), "Or the north.", { parent: root.id })];
    const page = await open(layerOf(me, { plans: [root] }, { thread: async () => ({ root, replies }) }));
    await page.page.openConversation("plans");
    await page.page.openThread("plans", root.id);
    assert.doesNotMatch(page.root.textContent, NEVER);
    // (Its first message, the count of its answers, then the answers.)
    assert.deepEqual(drawn(page, ".thread"), [
        ["message", "Bobby Stone", clockOf.format(noon(0)), "Which bed?"],
        ["day", "2 replies"],
        ["message", "Carol Reed", clockOf.format(noon(0) + MIN), "The south one."],
        ["message", "Carol Reed", "", "Or the north."],
    ]);
});

// ---- a row that cannot be drawn ----
//
// The plugin reads every member's file as typed records and the host hands the page JSON made by the plugin's own
// schema, so no member can put a value of the wrong kind in a field. A field of the wrong kind stands here for
// ANY reason one row's drawing throws (a fault of the page's own, say): what is held is that one row says so and
// everything around it is drawn.

/** What the machinery says of `fault` (made here by the same engine, so its words are never written down twice). */
const saidOf = (fault) => {
    try {
        fault();
    } catch (error) {
        return error.message;
    }
    throw new Error("nothing was thrown");
};
/** Something whose name cannot be read: its row cannot be drawn. */
const unnamed = (thing) => Object.defineProperty(thing, "name", { get: () => { throw new Error("a name that cannot be read"); } }); // prettier-ignore
/** The notice as it is on the page: [its sentence, what is under its Details ("" where it has none)]. */
const noticeOf = (page) => {
    const notice = page.body.children.find((el) => el.getAttribute("id") === "notice");
    if (!notice) return null;
    const behind = notice.querySelector("details");
    return [notice.nodes[0].textContent, behind ? words(behind.querySelector("p")) : ""];
};

test("one row, drawn or said not to be: what was drawn is handed on as it is; what cannot be is stood in for, and what the machinery said is told", () => {
    const made = { a: "row" };
    const calls = [];
    assert.equal(rows().row(() => made, () => calls.push("instead"), (error) => calls.push(error)), made); // prettier-ignore
    assert.deepEqual(calls, []);
    const thrown = new Error("this row cannot be made");
    const stood = { a: "plain row" };
    assert.equal(rows().row(() => { throw thrown; }, () => stood, (error) => calls.push(error)), stood); // prettier-ignore
    assert.deepEqual(calls, [thrown]);
});

each("a message that cannot be drawn, between two that can: its row says so, the others are drawn as ever, and what the machinery said is under the notice's Details", async (me) => {
    const at = noon(0);
    const plans = [line(BOBBY, at, "Seeds are ordered."), line(CAROL, at + MIN, "This one cannot be drawn.", { mentions: null }), line(me, at + 2 * MIN, "Thank you both.")];
    const detail = saidOf(() => null.includes(me));
    const page = await open(layerOf(me, { plans }));
    // (Nothing is wrong with the conversation the page opens in: no row says anything, and nothing is told.)
    assert.equal(page.all(".unshown").length, 0);
    assert.equal(noticeOf(page), null);
    await page.page.openConversation("plans");
    assert.deepEqual(drawn(page, ".main"), [
        ["day", "Today"],
        ["message", "Bobby Stone", clockOf.format(at), "Seeds are ordered."],
        ["event unshown", "This message cannot be shown."],
        ["message", "Me Myself", clockOf.format(at + 2 * MIN), "Thank you both."],
    ]);
    // The rest of the page is there: the teams, the lists, the title, the box to write in.
    assert.deepEqual(page.all(".rail .team").map((team) => team.getAttribute("aria-label")), ["Garden Club", "Create a team"]);
    assert.deepEqual(page.all(".side .channels .name").map(words), ["general", "plans"]);
    assert.equal(words(page.all(".main > header h2")[0]), "# plans");
    assert.equal(page.all(".main form.composer textarea").length, 1);
    // What the machinery said: under the notice's Details and on the console, and not in the row.
    assert.deepEqual(noticeOf(page), ["This message cannot be shown.", detail]);
    assert.deepEqual([page.page.state.notice, page.page.state.noticeDetail], ["This message cannot be shown.", detail]);
    assert.deepEqual(page.failures, [`TypeError: ${detail}`]);
    // Drawn again (something arrived), the row still says so, and nothing is told a second time.
    page.page.state.notice = "";
    await page.page.openConversation("plans");
    assert.equal(page.all(".main .unshown").length, 1);
    assert.equal(page.page.state.notice, "");
    assert.equal(page.failures.length, 1);
});

each("in a thread: a first message that cannot be drawn, and an answer that cannot; the rest of the thread is drawn", async (me) => {
    const at = noon(0);
    const root = line(BOBBY, at, "Which bed?", { mentions: 7 });
    const replies = [line(CAROL, at + MIN, "The south one.", { parent: root.id }), line(CAROL, at + 2 * MIN, "Or the north.", { parent: root.id, pictures: null }), line(me, at + 10 * MIN, "South.", { parent: root.id })];
    const page = await open(layerOf(me, { plans: [line(BOBBY, at, "Hello.")] }, { thread: async () => ({ root, replies }) }));
    await page.page.openConversation("plans");
    await page.page.openThread("plans", root.id);
    assert.deepEqual(drawn(page, ".thread"), [
        ["event unshown", "This message cannot be shown."],
        ["day", "3 replies"],
        ["message", "Carol Reed", clockOf.format(at + MIN), "The south one."],
        ["event unshown", "This message cannot be shown."],
        ["message", "Me Myself", clockOf.format(at + 10 * MIN), "South."],
    ]);
    assert.equal(page.all(".thread form.composer textarea").length, 1);
    assert.equal(page.failures.length, 2);
});

each("a change of how long messages are kept, whose row cannot be drawn: it says so, and the messages around it are drawn", async (me) => {
    const at = noon(0);
    const change = Object.defineProperty(line(BOBBY, at + MIN, "", { history: 30 }), "author", { get: () => { throw new Error("an author that cannot be read"); } }); // prettier-ignore
    const plans = [line(BOBBY, at, "Before."), change, line(CAROL, at + 2 * MIN, "After."), line(CAROL, at + 3 * MIN, "", { history: 7 })];
    const page = await open(layerOf(me, { plans }));
    await page.page.openConversation("plans");
    assert.deepEqual(drawn(page, ".main"), [
        ["day", "Today"],
        ["message", "Bobby Stone", clockOf.format(at), "Before."],
        ["event unshown", "This message cannot be shown."],
        ["day", "Today"],
        ["message", "Carol Reed", clockOf.format(at + 2 * MIN), "After."],
        ["event", "Carol Reed set history to 7 days"],
    ]);
    assert.deepEqual(page.failures, ["Error: an author that cannot be read"]);
});

each("Saved, Threads, Drafts: an entry that cannot be drawn says so in the list's own words, and the entries around it are listed", async (me) => {
    const at = noon(0);
    const entry = (text, more) => Object.assign({ conversation: "plans", line: line(BOBBY, at, text) }, more);
    const lists = {
        saved: [entry("Kept one."), entry("Kept, and not drawn.", { conversation: null }), entry("Kept three.")],
        threads: [{ conversation: "plans", root: line(BOBBY, at, "Which bed?"), last: line(CAROL, at + MIN, "South.") }, { conversation: null, root: line(BOBBY, at, "Not drawn."), last: null }],
        drafts: [{ conversation: null, text: "Not drawn." }, { conversation: "general", text: "Half a sentence" }],
    };
    const page = await open(layerOf(me, {}, { saved: async () => lists.saved, threads: async () => lists.threads, drafts: async () => lists.drafts }));
    const listed = async (kind) => (await page.page.openList(kind), page.all(".main .entries > li").map((entry) => [entry.children[0].className, words(entry)]));
    assert.deepEqual(await listed("saved"), [
        ["entry", "# plansBobby Stone Kept one."],
        ["event unshown", "This message cannot be shown."],
        ["entry", "# plansBobby Stone Kept three."],
    ]);
    assert.deepEqual(await listed("threads"), [
        ["entry", `# plansBobby Stone Which bed?Carol Reed South.${rows().ago(at + MIN, " · ")}`],
        ["event unshown", "This thread cannot be shown."],
    ]);
    assert.deepEqual(await listed("drafts"), [
        ["event unshown", "This draft cannot be shown."],
        ["entry", "# generalHalf a sentence"],
    ]);
    // (The list's title and the lists beside it are there.)
    assert.equal(words(page.all(".main > header h2")[0]), "Drafts & sent");
    assert.deepEqual(page.all(".side .channels .name").map(words), ["general", "plans"]);
    assert.equal(page.failures.length, 3);
});

each("the lists at the side: a channel and a teammate whose row cannot be drawn say so, cannot be pressed, and the rows around them are drawn", async (me) => {
    const layer = layerOf(me, { general: [line(BOBBY, noon(0), "Hello.")] });
    const team = await layer.team();
    team.channels.splice(1, 0, unnamed({ id: "odd", about: "", joined: true, members: [me], unread: 0, draft: false }));
    team.direct.unshift(unnamed({ id: `@${CAROL}`, account: CAROL, here: null, unread: 0 }));
    const page = await open(layer);
    const rowsOf = (list) => page.all(`.side .${list} > li > button`).map((button) => [words(button), button.hasAttribute("disabled")]);
    assert.deepEqual(rowsOf("channels"), [["#general", false], ["This channel cannot be shown.", true], ["#plans", false], ["Add channels", false]]); // prettier-ignore
    assert.deepEqual(rowsOf("direct"), [["This person cannot be shown.", true], ["BSBobby Stone", false], ["Invite people", false]]); // prettier-ignore
    // The conversation is drawn beside them, and the side's own rows above them.
    assert.deepEqual(drawn(page, ".main").map((row) => row.at(-1)), ["Today", "Hello."]);
    assert.deepEqual(page.all(".side .nav > li > button").map(words), ["Threads", "Drafts & sent", "Saved"]);
    // (Two rows could not be drawn: each is told once.)
    assert.deepEqual(page.failures, ["Error: a name that cannot be read", "Error: a name that cannot be read"]);
});

each("the teams at the edge: a team whose button cannot be drawn says so, cannot be pressed, and the teams around it are there", async (me) => {
    const teams = [{ id: "t1", name: "Garden Club" }, unnamed({ id: "t2" }), { id: "t3", name: "book circle" }];
    const page = await open(layerOf(me, { general: [line(BOBBY, noon(0), "Hello.")] }, { teams: async () => teams }));
    assert.deepEqual(
        page.all(".rail > button").map((button) => [words(button), button.getAttribute("aria-label"), button.hasAttribute("disabled")]),
        [["GC", "Garden Club", false], ["?", "This team cannot be shown.", true], ["BC", "book circle", false], ["", "Create a team", false]], // prettier-ignore
    );
    assert.deepEqual(drawn(page, ".main").map((row) => row.at(-1)), ["Today", "Hello."]);
    assert.deepEqual(noticeOf(page), ["This team cannot be shown.", "a name that cannot be read"]);
});

// ---- a conversation that is not there ----
//
// What reading shows can happen: an address that names a conversation the team has not (`?open=`); a team none of
// whose channels can be read at this start (a channel is in its maker's files, and a member whose files could not
// be read is left out); a draft kept on this device for a channel that is not in the team's list now.

const titleOf = (page) => page.all(".main > header h2").map(words).join();

each("an address that names a conversation the team has not: the team's first one is shown; one it has is opened", async (me) => {
    const lines = { general: [line(BOBBY, noon(0), "Hello.")], plans: [line(CAROL, noon(0), "The plan.")] };
    const page = await open(layerOf(me, lines), "?open=no-such-channel");
    assert.deepEqual(page.failures, []);
    assert.equal(noticeOf(page), null);
    assert.equal(titleOf(page), "# general");
    assert.deepEqual(drawn(page, ".main").map((row) => row.at(-1)), ["Today", "Hello."]);
    assert.equal(page.page.state.view.id, "general");
    assert.equal(page.all(".main form.composer textarea").length, 1);
    // (The address is still followed where it names one that is there.)
    const asked = await open(layerOf(me, lines), "?open=plans");
    assert.equal(titleOf(asked), "# plans");
    assert.deepEqual(drawn(asked, ".main").map((row) => row.at(-1)), ["Today", "The plan."]);
    // (The first one is general, wherever it is in the list; with no general, the first channel.)
    const layer = layerOf(me, lines);
    (await layer.team()).channels.reverse();
    assert.equal(titleOf(await open(layer, "?open=no-such-channel")), "# general");
    (await layer.team()).channels.pop();
    assert.equal(titleOf(await open(layer, "?open=no-such-channel")), "# plans");
});

each("a team none of whose channels can be read: its lists are drawn, the pane says there are none and has the way back, nothing is thrown", async (me) => {
    for (const search of ["", "?open=plans"]) {
        const layer = layerOf(me, {});
        (await layer.team()).channels.length = 0;
        const page = await open(layer, search);
        assert.deepEqual(page.failures, [], search);
        assert.equal(noticeOf(page), null, search);
        assert.deepEqual(page.all(".rail .team").map((team) => team.getAttribute("aria-label")), ["Garden Club", "Create a team"], search);
        assert.equal(words(page.all(".side h1")[0]), "Garden Club", search);
        assert.deepEqual(page.all(".side .channels > li > button").map(words), ["Add channels"], search);
        assert.deepEqual(page.all(".main")[0].children.map((part) => [part.tagName, words(part)]), [["header", ""], ["p", "No channels yet."]], search); // prettier-ignore
        assert.deepEqual(page.all(".main > header > button").map((button) => button.getAttribute("aria-label")), ["Back"], search);
    }
});

each("a draft kept for a channel that is not in the team now: it is listed with what was typed, opens the team's first conversation, and is not thrown away", async (me) => {
    const kept = [{ conversation: "old-channel", text: "Half a sentence" }, { conversation: "general", text: "Another one" }];
    const dropped = [];
    const page = await open(layerOf(me, { general: [line(BOBBY, noon(0), "Hello.")] }, { drafts: async () => kept, setDraft: async (...asked) => void dropped.push(asked) }));
    await page.page.openList("drafts");
    assert.deepEqual(page.all(".main .entries > li").map(words), ["# old-channelHalf a sentence", "# generalAnother one"]);
    await page.press(page.all(".main .entries > li > button")[0]);
    assert.equal(titleOf(page), "# general");
    assert.deepEqual(dropped, []);
    assert.deepEqual(page.failures, []);
});

each("a channel that is open, with a thread, and is not in what the team answers next: the team's first conversation is shown and the thread is closed", async (me) => {
    const root = line(CAROL, noon(0), "The plan.");
    const layer = layerOf(me, { general: [line(BOBBY, noon(0), "Hello.")], plans: [root] }, { thread: async () => ({ root, replies: [line(BOBBY, noon(0) + MIN, "Good.", { parent: root.id })] }) });
    const page = await open(layer);
    await page.page.openConversation("plans");
    await page.page.openThread("plans", root.id);
    assert.deepEqual([titleOf(page), page.all(".thread").length, page.root.getAttribute("data-pane")], ["# plans", 1, "thread"]);
    const [plans] = (await layer.team()).channels.splice(1, 1);
    layer.tell("changed");
    await page.settle();
    assert.deepEqual(page.failures, []);
    assert.deepEqual([titleOf(page), page.all(".thread").length], ["# general", 0]);
    assert.deepEqual(drawn(page, ".main").map((row) => row.at(-1)), ["Today", "Hello."]);
    // A narrow screen draws one pane. It was the thread's, and there is no thread now: it is the conversation's.
    assert.equal(page.root.getAttribute("data-pane"), "main");
    // Where the person was at the lists when it went, they are left there.
    (await layer.team()).channels.push(plans);
    await page.page.openConversation("plans");
    page.root.setAttribute("data-pane", "side");
    (await layer.team()).channels.pop();
    layer.tell("changed");
    await page.settle();
    assert.deepEqual([titleOf(page), page.root.getAttribute("data-pane")], ["# general", "side"]);
});

// ---- a thread that is not there ----
//
// What reading shows can happen: a thread goes with its first message, so one that is open when that message
// passes the conversation's limit has nothing to show; and what an answer answers is its writer's word, so an
// answer can name a first message that never was.

each("an answer that names a first message that is not there: its row is drawn, and pressing it opens nothing, says so, and leaves the page as it was", async (me) => {
    const plans = [line(BOBBY, noon(0), "Hello."), line(CAROL, noon(0) + MIN, "An answer to nothing.", { parent: "no-such-message", also: true })];
    const page = await open(layerOf(me, { plans }));
    await page.page.openConversation("plans");
    const replied = page.all(".main .line .replied");
    assert.deepEqual(replied.map(words), ["replied to a thread: an earlier message"]);
    await page.press(replied[0]);
    assert.deepEqual(page.failures, []);
    assert.deepEqual(noticeOf(page), ["This thread cannot be shown.", ""]);
    assert.equal(page.page.state.thread, null);
    assert.deepEqual([page.all(".thread").length, page.root.getAttribute("data-pane"), page.root.classList.contains("with-thread")], [0, "main", false]);
    // The page still draws: the next thing that arrives is shown.
    plans.push(line(BOBBY, noon(0) + 2 * MIN, "Still here."));
    await page.page.openConversation("plans");
    assert.deepEqual(drawn(page, ".main").map((row) => row.at(-1)), ["Today", "Hello.", "An answer to nothing.", "Still here."]);
});

each("a thread that is open when its first message goes (past the conversation's limit): its pane is closed, and the conversation stays", async (me) => {
    const root = line(CAROL, noon(0), "The plan.");
    let there = true;
    const layer = layerOf(me, { plans: [root] }, { thread: async () => (there ? { root, replies: [line(BOBBY, noon(0) + MIN, "Good.", { parent: root.id })] } : null) });
    const page = await open(layer);
    await page.page.openConversation("plans");
    await page.page.openThread("plans", root.id);
    assert.deepEqual([page.all(".thread").length, page.root.getAttribute("data-pane"), page.root.classList.contains("with-thread")], [1, "thread", true]);
    there = false;
    layer.tell("changed");
    await page.settle();
    assert.deepEqual(page.failures, []);
    assert.equal(page.page.state.thread, null);
    assert.deepEqual([page.all(".thread").length, page.root.getAttribute("data-pane"), page.root.classList.contains("with-thread")], [0, "main", false]);
    assert.equal(titleOf(page), "# plans");
    assert.equal(noticeOf(page), null);
    // Where the person was at the lists when it went, they are left there.
    there = true;
    await page.page.openThread("plans", root.id);
    page.root.setAttribute("data-pane", "side");
    there = false;
    layer.tell("changed");
    await page.settle();
    assert.deepEqual([page.all(".thread").length, page.root.getAttribute("data-pane")], [0, "side"]);
});
