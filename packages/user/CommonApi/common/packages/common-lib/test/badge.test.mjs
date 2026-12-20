// AN APP'S BADGE, READ (src/badge.ts): what a plugin says is held to the form and refused whole where it is not it;
// Home's part for one app's channel (listen, ask once, follow the event, say which notices are new, never another
// account's); several apps' notices as one list; the address a press opens. And the stand-in for Home that an
// app's own tests use (src/badge-stand-in.ts).
//
// Each check here names what it would catch: a table of rows reports every row that is wrong, so a fault planted in
// the code shows which rows it breaks.
import assert from "node:assert/strict";
import { test } from "node:test";

const { BADGE_CHANGED, BADGE_LINE_MAX, BADGE_METHOD, BADGE_NOTICES_MAX, BADGE_PATH_MAX, badgePathAllowed, followBadge, mergeNotices, placeOf, readBadge } = await import("../src/badge.ts");
const { homeStandIn } = await import("../src/badge-stand-in.ts");

const ALICE = "alice-4821";
const BOBBY = "bobby-7302";
/** The time of the newest block the reader's caller knows. */
const NOW = 1_800_000_500;

/**
 * THE TEXT A PAGE IS HANDED for a badge of two notices: the very text the plugin library's own test holds its
 * answer to (rust/psibase_client_plugin/tests/badge.rs, `TWO_AS_A_PAGE_IS_HANDED_IT`). An id above 2^53 - 1 is
 * digits in text, one at or below it a number.
 */
const AS_A_PAGE_IS_HANDED_IT = '{"count":2,"notices":[{"id":"9007199254740993","title":"Dana Reyes","text":"Lunch on Friday?","path":"/chat/dana-5503","at":1800000300},{"id":9007199254740991,"title":"Sam Okoro","text":"The draft is in our folder","path":"","at":1800000100}]}';
const TWO = {
    count: 2,
    notices: [
        { id: 9007199254740993n, title: "Dana Reyes", text: "Lunch on Friday?", path: "/chat/dana-5503", at: 1_800_000_300 },
        { id: 9007199254740991n, title: "Sam Okoro", text: "The draft is in our folder", path: "", at: 1_800_000_100 },
    ],
};

/** A notice as a plugin says it. */
const said = (id, more = {}) => ({ id, title: `title ${id}`, text: `text ${id}`, path: `/n/${id}`, at: 1_800_000_000, ...more });
/** The same as the reader gives it. */
const given = (id, more = {}) => ({ ...said(id, more), id: BigInt(id) });
/** A badge of notices with these ids, as a plugin says it. */
const badgeOf = (count, ...ids) => ({ count, notices: ids.map((id) => said(id)) });
const read = (value, notAfter = NOW) => readBadge(value, { notAfter });
/** "taken", or why not. */
const verdict = (value, notAfter = NOW) => {
    const got = read(value, notAfter);
    return got.ok ? "taken" : got.why;
};
/** The rows whose verdict is not the one named: `[what, verdict]`. */
const wrongRows = (rows, valueOf) => rows.map(([what, want, show]) => [show ?? what, want, verdict(valueOf(what))]).filter(([, want, got]) => want !== got);

// ---------------------------------------------------------------------
// readBadge

test("the text a page is handed is read: the form's members, each id held exactly", () => {
    assert.deepEqual(read(JSON.parse(AS_A_PAGE_IS_HANDED_IT)), { ok: true, badge: TWO });
});

test("an id is a 64-bit number, as a number up to 2^53 - 1 or as digits in text: held as a BigInt, and nothing else is one", () => {
    const taken = [
        [0, 0n],
        [5, 5n],
        [9007199254740991, 9007199254740991n],
        ["0", 0n],
        ["5", 5n],
        ["9007199254740992", 9007199254740992n],
        ["9007199254740993", 9007199254740993n],
        ["18446744073709551615", 18446744073709551615n],
    ];
    const wrong = taken.map(([id, want]) => [id, want, read({ count: 1, notices: [said(1, { id })] })]).filter(([, want, got]) => !got.ok || got.badge.notices[0].id !== want);
    assert.deepEqual(wrong, [], "ids not held as what they are");
    // A number beyond 2^53 - 1 has lost what it was. Text is digits, as written by a writer of numbers.
    const refused = [2 ** 53, 2 ** 64, -1, 1.5, NaN, Infinity, "18446744073709551616", "007", "", "12a", "-1", " 1", "1 ", "0x10", "1e3", null, true, {}, [5], undefined];
    assert.deepEqual(
        wrongRows(
            refused.map((id) => [id, "id", String(JSON.stringify(id) ?? id)]),
            (id) => ({ count: 1, notices: [said(1, { id })] }),
        ),
        [],
    );
});

test("a count is a whole number of 32 bits", () => {
    const rows = [
        [0, "taken"],
        [4294967295, "taken"],
        [4294967296, "count"],
        [-1, "count"],
        [1.5, "count"],
        [NaN, "count"],
        ["3", "count"],
        [true, "count"],
        [null, "count"],
        [undefined, "count"],
    ];
    assert.deepEqual(wrongRows(rows.map(([count, want]) => [count, want, String(count)]), (count) => ({ count, notices: [] })), []);
});

test("what is not a badge at all is refused: no object, no list of notices, a notice that is no object", () => {
    for (const value of [null, undefined, "badge", 7, [], [{ count: 0, notices: [] }]]) assert.equal(verdict(value), "not-a-badge", JSON.stringify(value));
    for (const notices of [undefined, null, "none", {}, 3]) assert.equal(verdict({ count: 0, notices }), "notices", JSON.stringify(notices));
    for (const one of [null, "notice", 7, [said(1)]]) assert.equal(verdict({ count: 1, notices: [one] }), "notices", JSON.stringify(one));
    // No notices is a badge: a count alone.
    assert.deepEqual(read({ count: 3, notices: [] }), { ok: true, badge: { count: 3, notices: [] } });
});

test("nine notices: the whole value is refused, not cut to eight", () => {
    assert.equal(BADGE_NOTICES_MAX, 8);
    assert.equal(verdict(badgeOf(9, 1, 2, 3, 4, 5, 6, 7, 8, 9)), "too-many");
    const eight = read(badgeOf(8, 1, 2, 3, 4, 5, 6, 7, 8));
    assert.equal(eight.ok && eight.badge.notices.length, 8);
});

test("a title and a text are text of at most 80 characters, counted in code points and not in UTF-16 units", () => {
    assert.equal(BADGE_LINE_MAX, 80);
    const rows = [
        // Outside the BMP: one character, two UTF-16 units.
        ["𝄞".repeat(80), "taken", "80 of two units"],
        ["𝄞".repeat(81), "refused", "81 of two units"],
        ["é".repeat(80), "taken", "80"],
        ["a".repeat(81), "refused", "81"],
        ["", "taken", "empty"],
        // Half of a pair by itself: text no plugin can say.
        ["a\ud800b", "refused", "half a pair"],
        [7, "refused", "a number"],
        [null, "refused", "null"],
        [undefined, "refused", "missing"],
    ];
    for (const member of ["title", "text"])
        assert.deepEqual(
            wrongRows(
                rows.map(([line, want, show]) => [line, want === "refused" ? member : want, `${member}: ${show}`]),
                (line) => ({ count: 1, notices: [said(1, { [member]: line })] }),
            ),
            [],
        );
});

/** A path, whether it is a place inside the app, and how to name it. The same rows as the plugin's side (badge.rs `paths`), and half a pair. */
const PATHS = (() => {
    const long = (bytes) => "/" + "a".repeat(bytes - 1);
    // "€" is three bytes: 1 + 85 * 3 = 256 bytes, in 86 characters.
    const wide = "/" + "€".repeat(85);
    return [
        ["", true, "(empty)"],
        ["/", true],
        ["/chat/7", true],
        ["/a//b", true],
        ["/?thread=7#last", true],
        ["/a b", true],
        ["/a~b", true],
        ["/a b", true, "/a(U+00A0)b"],
        [long(256), true, "256 bytes of letters"],
        [wide, true, "256 bytes in 86 characters"],
        // Not under the app's address at all.
        ["chat/7", false],
        ["?thread=7", false],
        ["https://x", false],
        // Another host, to a browser.
        ["//x", false],
        ["/\\x", false],
        // A backslash anywhere.
        ["/a\\b", false],
        // A control character.
        ["/a\u0000b", false, "/a(U+0000)b"],
        ["/\t/x", false, "/(tab)/x"],
        ["/a\nb", false, "/a(line end)b"],
        ["/a\u001fb", false, "/a(U+001F)b"],
        ["/a\u007fb", false, "/a(U+007F)b"],
        ["/a\u0080b", false, "/a(U+0080)b"],
        ["/a\u009fb", false, "/a(U+009F)b"],
        // One byte too long: in plain letters, and in wider characters.
        [long(257), false, "257 bytes of letters"],
        [wide + "a", false, "257 bytes in 87 characters"],
        // Half of a pair by itself: text no plugin can say.
        ["/a\ud800b", false, "/a(half a pair)b"],
    ];
})();

test("a path is the app's front or a place under one slash: the rule, row by row", () => {
    assert.equal(BADGE_PATH_MAX, 256);
    const wrong = PATHS.filter(([path, allowed]) => badgePathAllowed(path) !== allowed).map(([path, allowed, show]) => [show ?? path, allowed]);
    assert.deepEqual(wrong, [], "paths the rule takes for what they are not");
});

test("the reader refuses a notice whose path is not a place inside the app, and with it the whole value", () => {
    const rows = PATHS.map(([path, allowed, show]) => [path, allowed ? "taken" : "path", show ?? path]);
    assert.deepEqual(wrongRows(rows, (path) => ({ count: 2, notices: [said(1), said(2, { path })] })), []);
    for (const path of [7, null, undefined, ["/a"]]) assert.equal(verdict({ count: 1, notices: [said(1, { path })] }), "path", JSON.stringify(path));
});

test("`at` is a whole number of 32 bits", () => {
    const rows = [
        [0, "taken"],
        [4294967295, "taken"],
        [4294967296, "at"],
        [-1, "at"],
        [1.5, "at"],
        ["1800000000", "at"],
        [null, "at"],
        [undefined, "at"],
    ];
    const wrong = rows.map(([at, want]) => [String(at), want, verdict({ count: 1, notices: [said(1, { at })] }, 4294967295)]).filter(([, want, got]) => want !== got);
    assert.deepEqual(wrong, []);
});

test("an `at` later than the newest block the caller knows refuses the app's WHOLE value", () => {
    const value = (at) => ({ count: 3, notices: [said(3), said(2, { at }), said(1)] });
    assert.equal(verdict(value(NOW)), "taken", "the newest block's own time is not later");
    assert.equal(verdict(value(NOW + 1)), "later");
    assert.equal(verdict(value(NOW + 1), NOW + 1), "taken", "it is the caller who says the time");
    // A caller that names no time is told nothing is in time: it fails closed.
    assert.equal(verdict(value(NOW), NaN), "later");
    assert.deepEqual(readBadge(value(NOW), {}), { ok: false, why: "later" });
    // (No notices: nothing is later than anything.)
    assert.equal(verdict({ count: 1, notices: [] }, NaN), "taken");
});

test("two notices of one id: the whole value is refused, also where one says it as a number and one as text", () => {
    assert.equal(verdict(badgeOf(2, 5, 5)), "same-id");
    assert.equal(verdict(badgeOf(3, 5, 7, 5)), "same-id", "with another between them");
    assert.equal(verdict(badgeOf(2, 5, "5")), "same-id");
    assert.equal(verdict(badgeOf(2, "9007199254740993", "9007199254740992")), "taken", "ids a page's number cannot tell apart are two ids");
});

test("the notices are given newest first by id, whatever order the app said them in", () => {
    const got = read(badgeOf(4, 3, "9007199254740992", 7, "9007199254740993"));
    assert.deepEqual(got.ok && got.badge.notices.map((n) => n.id), [9007199254740993n, 9007199254740992n, 7n, 3n]);
});

test("what is given is the form's members and nothing a plugin put beside them", () => {
    const got = read({ count: 1, more: true, html: "<b>", notices: [{ ...said(4), html: "<img src=x>", more: 1 }] });
    assert.deepEqual(got, { ok: true, badge: { count: 1, notices: [given(4)] } });
});

// ---------------------------------------------------------------------
// followBadge

/** Lets what is waiting (an answer handed over, a failure) be taken. No timer. */
const settle = () => new Promise((done) => setImmediate(done));

/**
 * AN APP'S CHANNEL, played by hand: `answer` / `fail` settle the oldest open ask, `emit` raises `badge_changed`,
 * `session(user)` ends the session (as `user` from then on), `did` is what was asked of it, in order.
 */
const channelOf = (user = ALICE) => {
    const c = { user, did: [], open: [], events: new Set(), sessions: new Set() };
    c.channel = {
        call: (method) => (c.did.push(`call ${method}`), new Promise((resolve, reject) => c.open.push({ resolve, reject }))),
        on: (event, handler) => (c.did.push(`on ${event}`), c.events.add(handler), () => void c.events.delete(handler)),
        state: () => ({ user: c.user }),
        onSession: (handler) => (c.sessions.add(handler), () => void c.sessions.delete(handler)),
    };
    c.asks = () => c.did.filter((d) => d.startsWith("call")).length;
    c.answer = async (value) => (c.open.shift().resolve(value), await settle());
    c.fail = async (error) => (c.open.shift().reject(error), await settle());
    c.emit = (badge) => [...c.events].forEach((handler) => handler({ badge }));
    c.session = (as) => ((c.user = as), [...c.sessions].forEach((handler) => handler()));
    return c;
};
/** Home's part on a played channel: every picture it was shown. */
const follow = (c, more = {}) => {
    const f = { pictures: [], notAfter: NOW };
    f.follower = followBadge(c.channel, { account: ALICE, notAfter: () => f.notAfter, ...more }, (picture) => f.pictures.push(picture));
    f.last = () => f.pictures.at(-1);
    /** What a person sees after the last step: the count, the ids listed, the ids announced, the mark. */
    f.seen = () => {
        const p = f.last();
        return p && { count: p.count, listed: p.notices.map((n) => n.id), announced: p.announced.map((n) => n.id), mark: p.mark, ...(p.refused ? { refused: p.refused } : {}) };
    };
    return f;
};

test("the follower listens first, then asks `badge` once, then follows `badge_changed`", async () => {
    const c = channelOf();
    const f = follow(c);
    assert.deepEqual([BADGE_METHOD, BADGE_CHANGED], ["badge", "badge_changed"]);
    assert.deepEqual(c.did, ["on badge_changed", "call badge"], "the listener is there before the question is asked");
    assert.deepEqual(f.pictures, [], "nothing is shown before the app said anything");
    await c.answer(JSON.parse(AS_A_PAGE_IS_HANDED_IT));
    assert.deepEqual(f.pictures, [{ count: 2, notices: TWO.notices, announced: [], mark: 9007199254740993n }]);
    c.emit(badgeOf(3, 1, 2, 3));
    c.emit(badgeOf(0));
    assert.deepEqual(f.pictures.slice(1).map((p) => p.count), [3, 0], "each event is the whole new value");
    assert.equal(c.asks(), 1, "it asked once");
});

test("an app with no `badge` method has no badge, silently: nothing shown, nothing logged, not asked again", async () => {
    const c = channelOf();
    const f = follow(c);
    const logged = [];
    const real = { error: console.error, warn: console.warn, log: console.log };
    console.error = console.warn = console.log = (...words) => logged.push(words);
    try {
        await c.fail(Object.assign(new Error("no such method: badge"), { name: "ClientPluginError", source: "host", code: "no-method" }));
    } finally {
        Object.assign(console, real);
    }
    assert.deepEqual(f.pictures, []);
    assert.deepEqual(logged, []);
    assert.equal(c.asks(), 1);
    // (An app whose answer failed for another reason and that raises the event later is followed from then.)
    c.emit(badgeOf(1, 4));
    assert.deepEqual(f.seen(), { count: 1, listed: [4n], announced: [], mark: 4n });
});

test("a first answer with no mark sets the mark and announces nothing; after it only an id above the mark is announced, once", async () => {
    const c = channelOf();
    const f = follow(c);
    await c.answer(badgeOf(2, 7, 5));
    assert.deepEqual(f.seen(), { count: 2, listed: [7n, 5n], announced: [], mark: 7n });
    c.emit(badgeOf(4, 9, 8, 7, 5));
    assert.deepEqual(f.seen(), { count: 4, listed: [9n, 8n, 7n, 5n], announced: [9n, 8n], mark: 9n });
    assert.deepEqual(f.last().announced[0], given(9), "what is announced is the notice whole");
    // The count changed and the notices did not: nothing is new.
    c.emit(badgeOf(3, 9, 8, 7, 5));
    assert.deepEqual(f.seen(), { count: 3, listed: [9n, 8n, 7n, 5n], announced: [], mark: 9n });
    // A notice that comes below the mark (the app lists an older one again) is not news.
    c.emit(badgeOf(3, 9, 6));
    assert.deepEqual(f.seen(), { count: 3, listed: [9n, 6n], announced: [], mark: 9n });
});

test("with a mark from before, what is above it is announced at the first answer, and what is not above it never", async () => {
    const c = channelOf();
    const f = follow(c, { mark: 7n });
    await c.answer(badgeOf(3, 9, 7, 5));
    assert.deepEqual(f.seen(), { count: 3, listed: [9n, 7n, 5n], announced: [9n], mark: 9n });
    // The mark is at the newest already: the same answer on the next start of the page announces nothing.
    const c2 = channelOf();
    const again = follow(c2, { mark: 9n });
    await c2.answer(badgeOf(3, 9, 7, 5));
    assert.deepEqual(again.seen(), { count: 3, listed: [9n, 7n, 5n], announced: [], mark: 9n });
});

test("a first answer with no notices sets the mark below every id: the first notice that comes is announced", async () => {
    const c = channelOf();
    const f = follow(c);
    await c.answer(badgeOf(0));
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: -1n });
    c.emit(badgeOf(1, 0));
    assert.deepEqual(f.seen(), { count: 1, listed: [0n], announced: [0n], mark: 0n });
});

test("a value that is refused is no badge: nothing listed, nothing announced, the mark where it was; `again` reads it as of a newer block", async () => {
    const c = channelOf();
    const f = follow(c, { mark: 7n });
    await c.answer({ count: 2, notices: [said(9, { at: NOW + 60 }), said(7)] });
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 7n, refused: "later" });
    // The caller learns of a block that is not yet late enough, then of one that is. The app is asked nothing.
    f.notAfter = NOW + 59;
    f.follower.again();
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 7n, refused: "later" });
    f.notAfter = NOW + 60;
    f.follower.again();
    assert.deepEqual(f.seen(), { count: 2, listed: [9n, 7n], announced: [9n], mark: 9n });
    assert.equal(c.asks(), 1);
    // A good value, then one that is not the form: what was shown is not kept in its place.
    c.emit({ count: 1, notices: [said(10, { path: "//x" })] });
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 9n, refused: "path" });
    // An event that carries no badge is refused as any other value that is not one.
    [...c.events].forEach((handler) => handler(null));
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 9n, refused: "not-a-badge" });
    [...c.events].forEach((handler) => handler({ count: 1, notices: [] }));
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 9n, refused: "not-a-badge" });
});

test("when the plugin is started again for the same account, what was read is void: emptied, asked once more, and the old question's answer is dropped", async () => {
    const c = channelOf();
    const f = follow(c);
    await c.answer(badgeOf(2, 7, 5));
    // The session is over; the account is the same. The first question of the new session is open ...
    c.session(ALICE);
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 7n });
    assert.equal(c.asks(), 2);
    // ... and is over in its turn, before it was answered.
    c.session(ALICE);
    assert.equal(c.asks(), 3);
    const [old, current] = c.open.splice(0);
    current.resolve(badgeOf(3, 8, 7, 5));
    await settle();
    assert.deepEqual(f.seen(), { count: 3, listed: [8n, 7n, 5n], announced: [8n], mark: 8n }, "the mark is the account's: it outlives the session");
    // The answer to the question of the session that is over arrives late.
    old.resolve(badgeOf(1, 5));
    await settle();
    assert.deepEqual(f.seen(), { count: 3, listed: [8n, 7n, 5n], announced: [8n], mark: 8n });
    // `again` after a session ended and before the new one answered reads nothing of the old one.
    c.session(ALICE);
    f.follower.again();
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: 8n });
});

test("an answer that arrives after the channel's account changed is dropped, and `again` shows nothing while the channel runs as another", async () => {
    const c = channelOf();
    const f = follow(c);
    // Another account, before the app answered alice's question: nothing is asked for him here.
    c.session(BOBBY);
    assert.equal(c.asks(), 1);
    await c.answer(badgeOf(2, 7, 5));
    assert.deepEqual(f.seen(), { count: 0, listed: [], announced: [], mark: undefined });

    // (The channel says another account, and the end of the session has not been told yet.)
    const c2 = channelOf();
    const f2 = follow(c2);
    await c2.answer(badgeOf(2, 7, 5));
    c2.user = BOBBY;
    f2.follower.again();
    assert.equal(f2.pictures.length, 1, "`again` shows him nothing of hers");
    c2.emit(badgeOf(3, 9, 7, 5));
    assert.equal(f2.pictures.length, 1, "an event of her plugin's is dropped");
});

test("after `stop` nothing is followed, shown or announced", async () => {
    const c = channelOf();
    const f = follow(c);
    f.follower.stop();
    assert.deepEqual([c.events.size, c.sessions.size], [0, 0], "it listens to nothing");
    await c.answer(badgeOf(2, 7, 5));
    assert.deepEqual(f.pictures, [], "the answer to the question it had open is dropped");

    const c2 = channelOf();
    const f2 = follow(c2);
    await c2.answer(badgeOf(2, 7, 5));
    f2.follower.stop();
    f2.follower.again();
    assert.equal(f2.pictures.length, 1);
});

test("the follower starts no timer, whatever comes: a failed question, values, a refusal, a session's end", async () => {
    const real = { setTimeout: globalThis.setTimeout, setInterval: globalThis.setInterval };
    const timers = [];
    globalThis.setTimeout = (...a) => (timers.push("setTimeout"), real.setTimeout(...a));
    globalThis.setInterval = (...a) => (timers.push("setInterval"), real.setInterval(...a));
    try {
        const c = channelOf();
        const f = follow(c);
        await c.fail(new Error("the plugin is not there"));
        c.emit(badgeOf(1, 4));
        c.emit({ count: 1, notices: [said(5, { at: NOW + 1 })] });
        f.follower.again();
        c.session(ALICE);
        await c.fail(new Error("the session ended"));
        c.session(BOBBY);
        f.follower.stop();
    } finally {
        Object.assign(globalThis, real);
    }
    assert.deepEqual(timers, []);
});

// ---------------------------------------------------------------------
// The stand-in for Home

/** An app's fake of its channel, as an app's test would write one: two members. `value`: what its plugin holds. */
const appFake = (value) => {
    const fake = { value, handlers: new Set(), asked: 0 };
    fake.channel = {
        call: async (method) => {
            ++fake.asked;
            if (method !== "badge" || fake.value === undefined) throw new Error(`no such method: ${method}`);
            return fake.value;
        },
        on: (event, handler) => (event === "badge_changed" && fake.handlers.add(handler), () => void fake.handlers.delete(handler)),
    };
    /** The plugin holds another value, and says so. */
    fake.change = (next) => ((fake.value = next), [...fake.handlers].forEach((handler) => handler({ badge: next })));
    return fake;
};
const THIRD = { id: "9007199254740994", title: "Dana Reyes", text: "Or Thursday", path: "/chat/dana-5503", at: 1_800_000_360 };

test("the stand-in for Home, as the top of its file says to use it: the count, the notices, what was announced as new", async () => {
    const fake = appFake(JSON.parse(AS_A_PAGE_IS_HANDED_IT));
    const home = homeStandIn(fake.channel, { account: ALICE, notAfter: NOW });
    assert.equal(home.count, 0, "before the app answered");
    await home.settled();
    assert.equal(home.refused, undefined);
    assert.equal(home.count, 2);
    assert.deepEqual(home.notices.map((n) => n.title), ["Dana Reyes", "Sam Okoro"]);
    assert.deepEqual(home.announced, []);
    assert.equal(home.mark, 9007199254740993n);

    const two = JSON.parse(AS_A_PAGE_IS_HANDED_IT);
    fake.change({ count: 3, notices: [THIRD, ...two.notices] });
    assert.equal(home.count, 3);
    assert.deepEqual(home.announced.map((n) => n.text), ["Or Thursday"]);
    assert.equal(home.mark, 9007199254740994n);
    // Read: the third notice. Nothing is announced a second time.
    fake.change({ count: 2, notices: [THIRD, ...two.notices] });
    assert.equal(home.count, 2);
    assert.deepEqual(home.announced.map((n) => n.text), ["Or Thursday"]);
    assert.deepEqual(home.pictures.map((p) => p.count), [2, 3, 2], "every step is kept, in order");
    assert.equal(fake.asked, 1);
});

test("the stand-in: after the account changed nothing of the account before is shown, and an event that arrives then is dropped", async () => {
    const fake = appFake(badgeOf(2, 7, 5));
    const home = homeStandIn(fake.channel, { account: ALICE, notAfter: NOW, mark: 5n });
    await home.settled();
    assert.deepEqual([home.count, home.announced.map((n) => n.id)], [2, [7n]]);

    home.accountChanged(BOBBY);
    assert.deepEqual([home.count, home.notices, home.refused], [0, [], undefined]);
    // The plugin that ran for alice says one more thing.
    fake.change(badgeOf(3, 9, 7, 5));
    assert.deepEqual([home.count, home.notices], [0, []]);
    assert.deepEqual(home.announced.map((n) => n.id), [7n], "nothing more was announced");
    assert.equal(home.mark, 7n, "her mark is where she left it");
    assert.equal(fake.asked, 1, "nothing was asked for him on her follower");

    // She is back: the session is a new one, the question is asked of it, and what came meanwhile is new to her.
    home.accountChanged(ALICE);
    await home.settled();
    assert.deepEqual([home.count, home.announced.map((n) => n.id), home.mark], [3, [7n, 9n], 9n]);
    assert.equal(fake.asked, 2);
});

test("the stand-in: `settled` waits for an app that answers late, an app with no `badge` shows nothing, and a newer block is Home's to say", async () => {
    // An answer that takes a while.
    let answer;
    const slow = { call: () => new Promise((resolve) => (answer = resolve)), on: () => () => undefined };
    const home = homeStandIn(slow, { account: ALICE, notAfter: NOW });
    let settled = false;
    const waiting = home.settled().then(() => (settled = true));
    await settle();
    assert.equal(settled, false, "the app has not answered");
    answer(badgeOf(1, 4));
    await waiting;
    assert.equal(home.count, 1);

    // No `badge` method.
    const none = homeStandIn(appFake(undefined).channel, { account: ALICE, notAfter: NOW });
    await none.settled();
    assert.deepEqual([none.count, none.notices, none.refused, none.pictures], [0, [], undefined, []]);

    // A notice of a block Home has not heard of yet: refused, and taken when Home hears of it.
    const fake = appFake({ count: 1, notices: [said(4, { at: NOW + 3 })] });
    const early = homeStandIn(fake.channel, { account: ALICE, notAfter: NOW, mark: 0n });
    await early.settled();
    assert.deepEqual([early.count, early.refused], [0, "later"]);
    early.newestBlock(NOW + 3);
    assert.deepEqual([early.count, early.refused, early.announced.map((n) => n.id)], [1, undefined, [4n]]);
    early.stop();
    fake.change(badgeOf(2, 5, 4));
    assert.equal(early.count, 1, "after `stop` it follows nothing");
});

// ---------------------------------------------------------------------
// mergeNotices, placeOf

test("several apps' notices are one list, newest first: by the time, then by the app, then by the id", () => {
    const n = (id, at) => ({ id, title: "t", text: "x", path: "", at });
    const merged = mergeNotices([
        { app: "chat", notices: [n(9n, 100), n(3n, 300), n(7n, 300)] },
        { app: "tokens", notices: [n(1n, 200), n(2n, 300)] },
    ]);
    assert.deepEqual(
        merged.map((m) => [m.at, m.app, m.id]),
        [
            [300, "tokens", 2n],
            [300, "chat", 7n],
            [300, "chat", 3n],
            [200, "tokens", 1n],
            [100, "chat", 9n],
        ],
    );
    assert.deepEqual(merged[0], { id: 2n, title: "t", text: "x", path: "", at: 300, app: "tokens" }, "each is the notice whole, with its app");
});

const APP = "https://chat.net.example:8443";

test("the address a press opens is the path under the app's own origin", () => {
    assert.equal(placeOf(APP, "/chat/dana-5503?unread=1#last"), `${APP}/chat/dana-5503?unread=1#last`);
    assert.equal(placeOf(APP, ""), `${APP}/`, "no path: the app's front");
    // Every row the rule takes for a place inside the app has an address, and it is the app's.
    const outside = PATHS.filter(([, allowed]) => allowed).filter(([path]) => {
        const place = placeOf(APP, path);
        return place === null || new URL(place).origin !== APP;
    });
    assert.deepEqual(outside, []);
});

test("an address at another origin is never given, whatever the path: the browser's own reading decides", () => {
    const leaving = [
        "//evil.example/x",
        "/\\evil.example/x",
        "\\\\evil.example/x",
        "/\t/evil.example/x",
        "/\n/evil.example/x",
        "https://evil.example/x",
        "https://chat.net.example:8443.evil.example/",
        // The app's own name on another scheme or another port is another origin.
        "http://chat.net.example:8443/x",
        "https://chat.net.example/x",
        "javascript:alert(1)",
        "data:text/html,x",
    ];
    assert.deepEqual(leaving.map((path) => [path, placeOf(APP, path)]).filter(([, place]) => place !== null), []);
    // What is not an origin, exactly as a browser writes one, has no places.
    for (const origin of [`${APP}/`, `${APP}/sub`, "chat.net.example", "", "null"]) assert.equal(placeOf(origin, "/x"), null, origin);
});
