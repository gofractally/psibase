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
