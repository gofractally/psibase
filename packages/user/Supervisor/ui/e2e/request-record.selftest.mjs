// WHAT A WALK'S RECORD OF ITS REQUESTS SAYS (./request-record.mjs), HELD WITHOUT A BROWSER, A CHAIN OR ANYTHING THAT
// LISTENS: the record is played requests, the browser's account of them, a clock, and a stand-in for the walk's own
// request.
//
// A.  "no status" and "status N after M ms, body not ended" are told apart; a request that ended or failed is
//     unanswered no longer; what a failed one leaves.
// B.  Which unanswered requests are listed: longer than three seconds, the oldest twelve of a window, the rest counted.
// C.  What the browser's own record adds to a request with no status: whether it was given to a connection.
// D.  And to one with a status: the protocol, the connection, the times, the bytes against the Content-Length.
// E.  How the browser's account is matched to Playwright's: by method and whole address, the oldest first.
// F.  Of an address 140 characters are printed, and the match is by the whole of it.
// G.  Whether the frame that asked is still attached, asked when the line is printed.
// H.  Failed requests: counted by the browser's word, the last six listed.
// I.  THE WALK'S OWN REQUEST: at twenty seconds with no status and not before; to that request's host; once for a
//     request; three in a take; never again whatever it gave; not to a host that is not the chain's; its line under
//     the request's.
// J.  THE LIST AT A WALK'S END, and where a step failed: a line of counts for every window, the window the step stood in
//     first.
// K.  A WORKER'S OWN SCRIPT, whose end no walk is told: with its status line it is said as that, counted apart in its
//     window's line, and not among the unanswered; which request is one (kind script, the address the tab named a
//     worker for, a status line); the last three of a window listed.
// L.  THE FRAME'S OWN FETCH (`askedAgain`): which requests it is asked for (unanswered, of kind script, the oldest
//     three), with what; what each outcome is said as; the workers of the page, counted; what asking threw stays in
//     its line.
//
// EVERY LINE HERE IS SEEN RED by ./request-record.plants.mjs: for each line a change to request-record.mjs that
// turns it red (and says which lines it turns red, no more and no fewer). A line that no change there turns red
// fails that run.
//
// NOT HELD HERE (they need a browser and a chain; a walk on signin-lib.mjs shows them in its lines): that
// signin-lib.mjs feeds the record what the browser says, that the walk's own request is made on a new connection, and
// what signin-lib.mjs has a frame do for its own fetch (`frameFetches`: the fetch inside the frame, its limit, the
// page's workers as the browser library lists them).
//
//       node e2e/request-record.selftest.mjs
import { OWN_ASKS_A_TAKE, OWN_PATH, STUCK_MS, requestRecord } from "./request-record.mjs";

let passed = 0;
let failed = 0;
/** One line, by its id: `found()` is what the record gave, `as(found)` whether that is what the line holds. */
const hold = (id, name, found, as) => {
    let got;
    try {
        got = found();
    } catch (e) {
        got = `(it threw: ${e?.message ?? e})`;
    }
    if (as(got)) {
        passed += 1;
        console.log(`ok   ${id} ${name}`);
    } else {
        failed += 1;
        console.log(`FAIL ${id} ${name} — it gave ${JSON.stringify(got)}`);
    }
};
const is = (want) => (got) => JSON.stringify(got) === JSON.stringify(want);
const has = (...parts) => (got) => typeof got === "string" && parts.every((part) => got.includes(part));
const lacks = (...parts) => (got) => typeof got === "string" && parts.every((part) => !got.includes(part));
const ends = (part) => (got) => typeof got === "string" && got.endsWith(part);

/** What was put off is run, and what waits on a promise has its turn. */
const settle = () => new Promise((resolve) => setImmediate(resolve));
/**
 * A played take: a clock that passes when told (`pass`), and the walk's own requests as they were asked for (`asks`:
 * the host, and the two ways to answer one). `ask` false: the record is given no way to ask. `ours`: as the record
 * takes it.
 */
const played = ({ ask = true, ours } = {}) => {
    let at = 5_000_000;
    const due = [];
    const asks = [];
    const record = requestRecord({
        now: () => at,
        later: (fn, ms) => void due.push({ at: at + ms, fn, ran: false }),
        ...(ask ? { ask: (host) => new Promise((resolve, reject) => asks.push({ host, resolve, reject })) } : {}),
        ...(ours ? { ours } : {}),
    });
    /** `ms` pass: what was put off until a moment in them is run at that moment, in order. */
    const pass = async (ms) => {
        const end = at + ms;
        for (;;) {
            const next = due.filter((one) => !one.ran && one.at <= end).sort((x, y) => x.at - y.at)[0];
            if (!next) break;
            at = next.at;
            next.ran = true;
            next.fn();
            await settle();
        }
        at = end;
        await settle();
    };
    return { record, asks, pass };
};
const VAULT = "https://vault.net.example:8642";
const TAKE = `${VAULT}/take`;
/** A request of the window `w`, as Playwright tells of one. Gives its key. */
const request = (w, url = TAKE, more = {}) => {
    const key = {};
    w.asked(key, { method: "GET", kind: "fetch", url, asker: () => "attached", ...more });
    return key;
};
/** The record's list (`said`); where making it throws, one line that says so, and no line of a list is then found. */
const listOf = (t, how) => {
    try {
        return t.record.said(how);
    } catch (e) {
        return [`(the list was not made: ${e?.message ?? e})`];
    }
};
const unanswered = (lines) => lines.filter((line) => line.startsWith("unanswered "));
/** The unanswered line of the request for an address that ends in `mark`. */
const of = (lines, mark) => unanswered(lines).find((line) => line.includes(`${mark} — `)) ?? "(no such line)";
/** The unanswered line of the request asked `ms` ago. */
const aged = (lines, ms) => unanswered(lines).find((line) => line.startsWith(`unanswered for ${ms} ms `)) ?? "(no such line)";
/** The line under the unanswered line of the request for an address that ends in `mark`. */
const under = (lines, mark) => lines[lines.findIndex((line) => line.startsWith("unanswered ") && line.includes(`${mark} — `)) + 1];
const LEFT_0 = "— no status; it left the browser 0 ms after it was asked; ";
const NOT_SENT = "— no status; the browser has not said that it sent it; ";
const NOT_MATCHED = "— no status; the browser's own record of it was not matched; ";

// ------------------------------------------------------------------ A: no status, a status, ended, failed
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, TAKE);
    await t.pass(1000);
    const spoken = request(a, `${VAULT}/common/chainid`);
    await t.pass(40);
    a.status(spoken, 200);
    await t.pass(60);
    a.status(spoken, 500);
    await t.pass(3900);
    const lines = listOf(t, { stood: a });
    hold("A1", 'nothing was said of a request for 5 s: "no status"', () => lines[1], has("unanswered for 5000 ms in A's window, where the step stood: GET fetch https://vault.net.example:8642/take — no status; "));
    hold("A2", "the status line of another came after 40 ms: the status, when it came, and that the body has not ended", () => lines[2], has("unanswered for 4000 ms in A's window, where the step stood: GET fetch https://vault.net.example:8642/common/chainid — status 200 after 40 ms, body not ended; "));
    hold("A3", "the one that has a status is not said to have none", () => lines[2], lacks("no status"));
    hold("A4", "the one that has none is not said to have one", () => lines[1], lacks("body not ended"));
    hold("A5", "a status said a second time (Playwright tells of it, and the browser's record does): the first stands, with its time", () => lines[2], lacks("status 500", "after 100 ms"));
    const ended = request(a, `${VAULT}/a.js`);
    const broke = request(a, `${VAULT}/b.js`);
    await t.pass(120);
    a.finished(ended);
    a.failed(broke, "net::ERR_ABORTED");
    await t.pass(4880);
    const after = listOf(t, { stood: a });
    hold("A6", "a request whose body ended is unanswered no longer, and is counted as ended whole", () => [unanswered(after).some((line) => line.includes("/a.js")), /, (\d+ ended whole),/.exec(after[0])?.[1]], is([false, "1 ended whole"]));
    hold("A7", "one that failed is unanswered no longer, and is counted under the browser's word for the failure", () => [unanswered(after).some((line) => line.includes("/b.js")), /, (\d+ failed[^,]*),/.exec(after[0])?.[1]], is([false, "1 failed (net::ERR_ABORTED 1)"]));
    hold("A8", "the failed one has a line of its own: the browser's word, how long it had been asked, and which", () => after.at(-1), is("failed after 120 ms in A's window (net::ERR_ABORTED): GET fetch https://vault.net.example:8642/b.js"));
    hold("A9", "the window's line of counts: asked, ended whole, failed, unanswered, and of those the ones older than three seconds", () => after[0], has("A's window: 4 requests asked, 1 ended whole, 1 failed (net::ERR_ABORTED 1), 2 unanswered (2 for more than 3000 ms); "));
    let threw = "";
    try {
        a.status({}, 200);
        a.finished({});
        a.failed({}, "net::ERR_FAILED");
    } catch (e) {
        threw = String(e?.message ?? e);
    }
    hold("A10", "a status, an end and a failure of requests the record was never told of: nothing is thrown, and nothing is counted", () => [threw, listOf(t)[0].split(";")[0]], is(["", "A's window: 4 requests asked, 1 ended whole, 1 failed (net::ERR_ABORTED 1), 2 unanswered (2 for more than 3000 ms)"]));
}

// ------------------------------------------------------------------ B: which are listed
{
    const t = played();
    const a = t.record.window("A's window");
    for (let i = 0; i < 15; i += 1) {
        request(a, `${VAULT}/r${i}`);
        await t.pass(100);
    }
    await t.pass(2800);
    const lines = listOf(t, { stood: a });
    hold("B1", "asked 3000 ms ago to the millisecond: not listed yet; 3100 ms ago: listed (thirteen of fifteen are older than three seconds)", () => lines[0], has("15 unanswered (13 for more than 3000 ms)"));
    hold("B2", "no more than twelve of a window are listed", () => unanswered(lines).length, is(12));
    hold("B3", "and how many more there are is said", () => lines.at(-1), is("and 1 more unanswered in A's window, each asked later than those"));
    hold("B4", "the twelve are the OLDEST, the oldest first", () => unanswered(lines).map((line) => /^unanswered for (\d+) ms .*\/(r\d+) — /.exec(line)?.slice(1).join(" ")), is(Array.from({ length: 12 }, (_, i) => `${4300 - 100 * i} r${i}`)));
}

// ------------------------------------------------------------------ C: the browser's record of a request with no status
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, `${VAULT}/one`);
    a.sent("1", { method: "GET", url: `${VAULT}/one`, stamp: 100 });
    await t.pass(3);
    a.left("1");
    request(a, `${VAULT}/two`);
    a.sent("2", { method: "GET", url: `${VAULT}/two`, stamp: 100.003 });
    request(a, `${VAULT}/three`);
    // (The browser's two words in the other order.)
    a.left("4");
    a.sent("4", { method: "GET", url: `${VAULT}/four`, stamp: 100.003 });
    request(a, `${VAULT}/four`);
    await t.pass(4000);
    const lines = listOf(t, { stood: a });
    hold("C1", "the browser said that it gave the request to a connection: how long after it was asked", () => of(lines, "/one"), has("— no status; it left the browser 3 ms after it was asked; "));
    hold("C2", "the browser said that the request was to be sent, and no more: it is not said to have left", () => of(lines, "/two"), has(NOT_SENT));
    hold("C3", "the browser's record has nothing for the request: that is said, and not that it was not sent", () => of(lines, "/three"), has(NOT_MATCHED));
    hold("C4", "the browser's two words in the other order (given to a connection, then to be sent): taken all the same", () => of(lines, "/four"), has(LEFT_0));
}

// ------------------------------------------------------------------ D: the browser's record of a request with a status
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, `${VAULT}/five`);
    a.sent("5", { method: "GET", url: `${VAULT}/five`, stamp: 200 });
    a.left("5");
    await t.pass(25);
    a.head("5", { status: 404, protocol: "http/1.1", connectionId: 87, connectionReused: true, length: 2048, began: 200.002, sent: 1, headers: 24 });
    a.data("5", { decoded: 500, encoded: 480 });
    a.data("5", { decoded: 12, encoded: 12 });
    const six = request(a, `${VAULT}/six`);
    a.sent("6", { method: "GET", url: `${VAULT}/six` });
    await t.pass(10);
    a.status(six, 200);
    a.head("6", { status: 200, protocol: "http/1.1", connectionId: 88, connectionReused: false });
    const seven = request(a, `${VAULT}/seven`);
    await t.pass(7);
    a.status(seven, 200);
    request(a, `${VAULT}/eight`);
    a.sent("8", { method: "GET", url: `${VAULT}/eight` });
    a.head("8", { status: 204 });
    let threw = "";
    try {
        a.head("nobody", { status: 200, protocol: "h2", connectionId: 99 });
        a.data("nobody", { decoded: 1, encoded: 1 });
        a.ended("nobody");
    } catch (e) {
        threw = String(e?.message ?? e);
    }
    await t.pass(4000);
    const lines = listOf(t, { stood: a });
    hold("D1", "a status line that only the browser's record told of: the status, and when", () => of(lines, "/five"), has("— status 404 after 25 ms, body not ended; "));
    hold("D2", "the protocol and the connection, one that had been used before", () => of(lines, "/five"), has("; http/1.1, connection 87 (used before); "));
    hold("D3", "when the browser began the request, sent it and had the headers", () => of(lines, "/five"), has("; by the browser's clock: begun 2 ms after it was asked for, sent 1 ms after it was begun, the headers 24 ms after it was begun; "));
    hold("D4", "the bytes of the body that came, in both counts, against the Content-Length", () => of(lines, "/five"), has("; 512 bytes of its body received (492 as they came), Content-Length 2048; "));
    hold("D5", "a connection that had not been used before", () => of(lines, "/six"), has("— status 200 after 10 ms, body not ended; http/1.1, connection 88 (new); "));
    hold("D6", "no times given: no line of times", () => of(lines, "/six"), lacks("by the browser's clock"));
    hold("D7", "no Content-Length given: said as not given", () => of(lines, "/six"), has("; 0 bytes of its body received (0 as they came), Content-Length not given; "));
    hold("D8", "a status line Playwright told of, and nothing of the browser's for it: protocol and connection not known", () => of(lines, "/seven"), has("— status 200 after 7 ms, body not ended; protocol and connection not known; "));
    hold("D9", "the window's line of counts: the status lines the browser's record told of, by protocol, and the connections they came on", () => lines[0], ends("; the browser's record: 2 over http/1.1, 1 over a protocol not said, on 2 connections"));
    hold("D10", "a status line of the browser's record that names no protocol and no connection: each said as not said, and the connection neither as new nor as used", () => of(lines, "/eight"), has("— status 204 after 0 ms, body not ended; protocol not said, connection not said; 0 bytes of its body received (0 as they came), Content-Length not given; "));
    hold("D11", "the browser's words for an id it never said was to be sent (headers, bytes, the end): nothing is thrown", () => threw, is(""));
}

// ------------------------------------------------------------------ E: how the two accounts are matched
{
    const t = played();
    const a = t.record.window("A's window");
    // (Two requests for one address, then the browser's two accounts.)
    request(a, TAKE, { method: "POST" });
    await t.pass(1);
    request(a, TAKE, { method: "POST" });
    await t.pass(1);
    a.sent("b1", { method: "POST", url: TAKE });
    a.left("b1");
    a.sent("b2", { method: "POST", url: TAKE });
    await t.pass(1);
    // (The browser's two accounts, then the two requests.)
    a.sent("b3", { method: "POST", url: `${VAULT}/give` });
    a.left("b3");
    a.sent("b4", { method: "POST", url: `${VAULT}/give` });
    request(a, `${VAULT}/give`, { method: "POST" });
    await t.pass(1);
    request(a, `${VAULT}/give`, { method: "POST" });
    await t.pass(1);
    // (Another method for the address.)
    a.sent("b5", { method: "PUT", url: `${VAULT}/put` });
    a.left("b5");
    request(a, `${VAULT}/put`);
    await t.pass(1);
    // (An address with a fragment: the browser's account of it has none.)
    a.sent("b6", { method: "GET", url: `${VAULT}/page` });
    a.left("b6");
    request(a, `${VAULT}/page#part`);
    await t.pass(1);
    // (An account of the browser's that was over before any request was matched to it.)
    a.sent("b7", { method: "GET", url: `${VAULT}/again` });
    a.left("b7");
    a.ended("b7");
    request(a, `${VAULT}/again`);
    await t.pass(1);
    // (A request that was over before the browser's account of it came.)
    a.failed(request(a, `${VAULT}/once`), "net::ERR_ABORTED");
    a.sent("b8", { method: "GET", url: `${VAULT}/once` });
    a.left("b8");
    request(a, `${VAULT}/once`);
    await t.pass(1);
    // (The browser's id said again: a redirect. Its word for the request after it comes before the id is said again.)
    request(a, `${VAULT}/old`);
    a.sent("b9", { method: "GET", url: `${VAULT}/old` });
    a.left("b9");
    a.left("b9");
    a.sent("b9", { method: "GET", url: `${VAULT}/new` });
    await t.pass(1);
    request(a, `${VAULT}/new`);
    // IN A SECOND WINDOW (a window's list has twelve lines at most):
    const b = t.record.window("B's window");
    // (The browser's account, its status line and all, before Playwright tells of the request.)
    b.sent("b10", { method: "GET", url: `${VAULT}/early` });
    b.head("b10", { status: 200, protocol: "http/1.1", connectionId: 5, connectionReused: true });
    await t.pass(1);
    request(b, `${VAULT}/early`);
    // (The id said again before any request was matched to what it said first.)
    b.sent("b11", { method: "GET", url: `${VAULT}/gone-by` });
    b.sent("b11", { method: "GET", url: `${VAULT}/next` });
    request(b, `${VAULT}/gone-by`);
    // (A word that came before its id, used for the first request of the id: the next of that id has none.)
    b.left("b12");
    b.sent("b12", { method: "GET", url: `${VAULT}/h1` });
    b.sent("b12", { method: "GET", url: `${VAULT}/h2` });
    request(b, `${VAULT}/h2`);
    // (Two thousand words that came before their ids, and one more.)
    for (let i = 0; i < 2000; i += 1) b.left(`w${i}`);
    b.left("kept");
    b.sent("w0", { method: "GET", url: `${VAULT}/w0` });
    request(b, `${VAULT}/w0`);
    b.sent("kept", { method: "GET", url: `${VAULT}/kept` });
    request(b, `${VAULT}/kept`);
    await t.pass(3999);
    const lines = listOf(t, { stood: a });
    hold("E1", "two requests for one address, then the browser's two accounts: the OLDER request has the browser's first", () => [aged(lines, 4010).includes("— no status; it left the browser 2 ms after it was asked; "), aged(lines, 4009).includes(NOT_SENT)], is([true, true]));
    hold("E2", "the browser's two accounts, then two requests: the first request has the browser's first", () => [aged(lines, 4007).includes(LEFT_0), aged(lines, 4006).includes(NOT_SENT)], is([true, true]));
    hold("E3", "another method for an address is another request: not matched", () => aged(lines, 4005), has(NOT_MATCHED));
    hold("E4", "an address with a fragment is matched without it", () => aged(lines, 4004), has("/page#part — no status; it left the browser 0 ms after it was asked; "));
    hold("E5", "an account of the browser's that was over before any request was matched to it is matched to none after", () => aged(lines, 4003), has(NOT_MATCHED));
    hold("E6", "a request that was over before the browser's account came is not matched to it: the next request for that address is", () => aged(lines, 4002), has(LEFT_0));
    hold("E7", "the browser's id said again (a redirect): the request before keeps what was said of it", () => aged(lines, 4001), has("/old — no status; it left the browser 0 ms after it was asked; "));
    hold("E8", "and the request after has the word that came for it before the id was said again", () => aged(lines, 4000), has("/new — no status; it left the browser 0 ms after it was asked; "));
    hold("E9", "the browser's account came first, its status line too: the request has that status, at no time before 0", () => of(lines, "/early"), has("/early — status 200 after 0 ms, body not ended; http/1.1, connection 5 (used before); "));
    hold("E10", "no more than two thousand words that came before their ids are kept: one more lets them go, and is kept itself", () => [of(lines, "/w0").includes(NOT_SENT), of(lines, "/kept").includes(LEFT_0)], is([true, true]));
    hold("E11", "an id said again before any request was matched to what it said first: that account is matched to no request after", () => of(lines, "/gone-by"), has(NOT_MATCHED));
    hold("E12", "a word that came before its id is the first request's of that id, and not the next one's too", () => of(lines, "/h2"), has(NOT_SENT));
}

// ------------------------------------------------------------------ F: how much of an address
{
    const t = played();
    const a = t.record.window("A's window");
    const most = `${VAULT}/sign-in.html?path=${"p".repeat(140)}`;
    request(a, `${most}&enter=FIRSTTAIL`);
    await t.pass(1);
    request(a, `${most}&enter=SECONDTAIL`);
    a.sent("t2", { method: "GET", url: `${most}&enter=SECONDTAIL` });
    a.left("t2");
    await t.pass(4000);
    const lines = listOf(t, { stood: a });
    hold("F1", "of an address its first 140 characters are printed, and nothing after them", () => [unanswered(lines).map((line) => /stood: (.*) — /.exec(line)?.[1]), lines.join("\n").includes("TAIL")], is([[`GET fetch ${most.slice(0, 140)}`, `GET fetch ${most.slice(0, 140)}`], false]));
    hold("F2", "and the browser's account is matched by the WHOLE address: the request it is of has it, the other has none", () => [aged(lines, 4001).includes("; the browser's own record of it was not matched; "), aged(lines, 4000).includes("; it left the browser 0 ms after it was asked; ")], is([true, true]));
}

// ------------------------------------------------------------------ G: the frame that asked
{
    const t = played();
    const a = t.record.window("A's window");
    let frame = "attached";
    request(a, `${VAULT}/a1`, { asker: () => frame });
    request(a, `${VAULT}/a2`, { asker: () => "moved" });
    request(a, `${VAULT}/a3`, { asker: () => "attached" });
    request(a, `${VAULT}/a4`, {
        asker: () => {
            throw new Error("the tab is closed");
        },
    });
    request(a, `${VAULT}/a5`, { asker: undefined });
    await t.pass(4000);
    frame = "gone";
    const lines = listOf(t, { stood: a });
    hold("G1", "the frame went away after it asked: GONE (it is asked when the line is printed, not when the request was made)", () => of(lines, "/a1"), ends("; THE FRAME THAT ASKED IS GONE"));
    hold("G2", "still attached, at another address than it asked from", () => of(lines, "/a2"), ends("; the frame that asked is still attached, at another address than it asked from"));
    hold("G3", "still attached", () => of(lines, "/a3"), ends("; the frame that asked is still attached"));
    hold("G4", "where asking throws: not known, and the line is printed all the same", () => of(lines, "/a4"), ends("; whether the frame that asked is still attached is not known"));
    hold("G5", "where there is nobody to ask: not known", () => of(lines, "/a5"), ends("; whether the frame that asked is still attached is not known"));
}

// ------------------------------------------------------------------ H: failed requests
{
    const t = played();
    const a = t.record.window("A's window");
    const word = (i) => (i === 2 ? "net::ERR_CONNECTION_RESET" : "net::ERR_ABORTED");
    for (let i = 0; i < 8; i += 1) {
        const key = request(a, `${VAULT}/f${i}`);
        await t.pass(10 + i);
        a.failed(key, word(i));
    }
    const lines = listOf(t);
    hold("H1", "failures are counted under the browser's word for each", () => lines[0], has("8 requests asked, 0 ended whole, 8 failed (net::ERR_ABORTED 7, net::ERR_CONNECTION_RESET 1), 0 unanswered (0 for more than 3000 ms)"));
    hold("H2", "the LAST six of a window are listed, the oldest of them first", () => lines.slice(1), is([2, 3, 4, 5, 6, 7].map((i) => `failed after ${10 + i} ms in A's window (${word(i)}): GET fetch ${VAULT}/f${i}`)));
}

// ------------------------------------------------------------------ I: the walk's own request
const made = (host = "vault.net.example:8642") => `     the walk's own GET ${OWN_PATH} to ${host} on a new connection, ${STUCK_MS} ms after that request was asked`;
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, TAKE);
    await t.pass(STUCK_MS - 1);
    hold("I1", "a millisecond short of twenty seconds with no status: the walk has asked for nothing", () => t.asks.length, is(0));
    await t.pass(1);
    hold("I2", "at twenty seconds: ONE request of the walk's own, to that request's host", () => t.asks.map((one) => one.host), is(["vault.net.example:8642"]));
    await t.pass(1500);
    const lines = listOf(t, { stood: a });
    hold("I3", "its line stands under the request's line", () => [lines[1]?.startsWith("unanswered for 21500 ms in A's window, where the step stood: GET fetch https://vault.net.example:8642/take — no status; "), lines[2]?.startsWith(made())], is([true, true]));
    hold("I4", "not answered yet: said, with how long ago it was made", () => lines[2], is(`${made()}: NOT ANSWERED in the 1500 ms since (the node has not answered a new connection)`));
}
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, TAKE);
    await t.pass(STUCK_MS + 14);
    t.asks[0]?.resolve({ status: 200 });
    await settle();
    await t.pass(986);
    hold("I5", "answered: the status, and how fast from when the walk asked", () => under(listOf(t, { stood: a }), "/take"), is(`${made()}: answered with status 200 after 14 ms (the node answers a new connection)`));
    await t.pass(3 * STUCK_MS);
    hold("I6", "ONCE for a request: a minute later, still unanswered, the walk has asked the one time", () => t.asks.length, is(1));
}
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, TAKE);
    await t.pass(STUCK_MS + 9);
    t.asks[0]?.resolve({ error: "ECONNREFUSED" });
    await settle();
    await t.pass(991);
    hold("I7", "not answered: the reason, and after how long", () => under(listOf(t, { stood: a }), "/take"), is(`${made()}: NOT ANSWERED after 9 ms, ECONNREFUSED (the node did not answer a new connection)`));
    await t.pass(3 * STUCK_MS);
    hold("I8", "NEVER A RETRY: the one that was not answered is not made again", () => t.asks.length, is(1));
}
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, `${VAULT}/thrown`);
    await t.pass(100);
    request(a, `${VAULT}/empty`);
    await t.pass(STUCK_MS + 3);
    t.asks[0]?.reject(new Error("socket hang up"));
    t.asks[1]?.resolve({});
    await settle();
    await t.pass(500);
    const lines = listOf(t, { stood: a });
    hold("I9", "the walk's own request ended in something thrown: not answered, with what was thrown", () => under(lines, "/thrown"), is(`${made()}: NOT ANSWERED after 103 ms, socket hang up (the node did not answer a new connection)`));
    hold("I10", "it gave neither a status nor a reason: not answered, and never said to be answered", () => under(lines, "/empty"), is(`${made()}: NOT ANSWERED after 3 ms, it gave no status (the node did not answer a new connection)`));
}
for (const [id, what, then] of [
    ["I11", "its status line came (Playwright told of it)", (a, key) => a.status(key, 200)],
    ["I12", "its status line came (the browser's record alone told of it)", (a) => a.head("n", { status: 200, protocol: "http/1.1" })],
    ["I13", "its body ended", (a, key) => a.finished(key)],
    ["I14", "it failed", (a, key) => a.failed(key, "net::ERR_ABORTED")],
]) {
    const t = played();
    const a = t.record.window("A's window");
    const key = request(a, TAKE);
    a.sent("n", { method: "GET", url: TAKE });
    await t.pass(STUCK_MS - 1);
    then(a, key);
    await t.pass(3 * STUCK_MS);
    hold(id, `a millisecond short of twenty seconds ${what}: the walk asks for nothing, then or later`, () => t.asks.length, is(0));
}
{
    const t = played();
    const a = t.record.window("A's window");
    const b = t.record.window("B's window");
    request(a, `${VAULT}/c1`);
    await t.pass(100);
    request(b, "https://supervisor.net.example:8642/c2");
    await t.pass(100);
    request(a, `${VAULT}/c3`);
    await t.pass(100);
    request(b, `${VAULT}/c4`);
    await t.pass(STUCK_MS + 1000);
    hold("I15", "four requests of two windows stuck in one take: THREE requests of the walk's own, to the hosts of the first three", () => t.asks.map((one) => one.host), is(["vault.net.example:8642", "supervisor.net.example:8642", "vault.net.example:8642"]));
    hold("I16", "the fourth has none, and the line under it says why", () => under(listOf(t), "/c4"), is(`     no request of the walk's own was made for it: ${OWN_ASKS_A_TAKE} were made in this take already`));
    request(a, `${VAULT}/c5`);
    await t.pass(3 * STUCK_MS);
    hold("I17", "and no later one has either", () => t.asks.length, is(3));
}
{
    const t = played({ ours: (host) => host.endsWith(".net.example:8642") });
    const a = t.record.window("A's window");
    request(a, "https://elsewhere.example/x");
    await t.pass(STUCK_MS);
    hold("I18", "a request to a host that is not the chain's: the walk asks that host nothing, and the line under it says so", () => [t.asks.length, under(listOf(t), "/x")], is([0, "     no request of the walk's own was made for it: elsewhere.example is not the chain's"]));
    for (let i = 0; i < 3; i += 1) request(a, `${VAULT}/o${i}`);
    await t.pass(STUCK_MS);
    hold("I19", "and it was not counted among the three", () => t.asks.map((one) => one.host), is(["vault.net.example:8642", "vault.net.example:8642", "vault.net.example:8642"]));
}
{
    const t = played({ ask: false });
    const a = t.record.window("A's window");
    request(a, TAKE);
    await t.pass(STUCK_MS + 1000);
    const lines = listOf(t, { stood: a });
    hold("I20", "a record that was given no way to ask: nothing stands under the request's line", () => [lines.length, lines[1]?.startsWith("unanswered for 21000 ms ")], is([2, true]));
}
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, "not an address");
    let threw = "";
    await t.pass(STUCK_MS + 1000).catch((e) => (threw = String(e?.message ?? e)));
    hold("I21", "a request whose address is no address: nothing is asked, nothing is thrown, and its line is printed", () => [threw, t.asks.length, unanswered(listOf(t)).length], is(["", 0, 1]));
}

// ------------------------------------------------------------------ J: the list at a walk's end, and where a step failed
{
    const t = played();
    const a = t.record.window("A's window");
    const b = t.record.window("B's window");
    t.record.window("C's window");
    request(a, TAKE);
    const whole = request(b, `${VAULT}/ok`);
    b.sent("k", { method: "GET", url: `${VAULT}/ok` });
    b.head("k", { status: 200, protocol: "http/1.1", connectionId: 3 });
    b.finished(whole);
    b.ended("k");
    request(b, `${VAULT}/held`);
    await t.pass(5000);
    const STATE = "no status; the browser's own record of it was not matched; the frame that asked is still attached";
    hold("J1", "AT A WALK'S END: a line of counts for every window, one that asked for nothing too, and each window's unanswered lines; no line speaks of a step", () => listOf(t), is([
        "A's window: 1 requests asked, 0 ended whole, 0 failed, 1 unanswered (1 for more than 3000 ms); the browser's record: no status line, on 0 connections",
        `unanswered for 5000 ms in A's window: GET fetch ${TAKE} — ${STATE}`,
        "B's window: 2 requests asked, 1 ended whole, 0 failed, 1 unanswered (1 for more than 3000 ms); the browser's record: 1 over http/1.1, on 1 connections",
        `unanswered for 5000 ms in B's window: GET fetch ${VAULT}/held — ${STATE}`,
        "C's window: 0 requests asked, 0 ended whole, 0 failed, 0 unanswered (0 for more than 3000 ms); the browser's record: no status line, on 0 connections",
    ]));
    const where = listOf(t, { stood: b }).map((line) => line.split(":")[0]);
    hold("J2", "WHERE A STEP FAILED: the window the step stood in comes first", () => where.filter((line) => !line.startsWith("unanswered ")), is(["B's window", "A's window", "C's window"]));
    hold("J3", "and every unanswered line says whether it is of that window", () => where.filter((line) => line.startsWith("unanswered ")), is(["unanswered for 5000 ms in B's window, where the step stood", "unanswered for 5000 ms in A's window, NOT where the step stood"]));
    hold("J4", "what a step can say of its own window (`held`): for how long, which, and what is known of each", () => a.held(), is([{ ms: 5000, what: `GET fetch ${TAKE}`, state: STATE }]));
}

// ------------------------------------------------------------------ K: a worker's own script
/** The lines of workers' own scripts. */
const scripts = (lines) => lines.filter((line) => line.startsWith("asked "));
/** The line of the worker's own script at an address that ends in `mark`. */
const script = (lines, mark) => scripts(lines).find((line) => line.includes(`${mark} — `)) ?? "(no such line)";
const NOT_TOLD = "; a worker's own script: its end is not told to the walk";
{
    const t = played();
    const a = t.record.window("A's window");
    const W1 = `${VAULT}/worker-1.js`;
    const W2 = `${VAULT}/worker-2.js`;
    const W3 = `${VAULT}/worker-3.js`;
    const W4 = `${VAULT}/worker-4.js`;
    // (The tab names three workers before any request is told of: two by their scripts' addresses as they are, one with a fragment.)
    a.worker(W1);
    a.worker(W3);
    a.worker(`${W4}#part`);
    // FIRST THE THREE THAT ARE NOT ONE (asked first: of a window's workers' own scripts the last three are listed).
    // (A worker's own script that has no status line.)
    request(a, W3, { kind: "script" });
    // (Another kind of request for the address of a worker's script.)
    const fetched = request(a, W1);
    await t.pass(2);
    a.status(fetched, 200);
    // (A script the tab names no worker for.)
    const plain = request(a, `${VAULT}/plain.js`, { kind: "script" });
    await t.pass(1);
    a.status(plain, 200);
    // THEN THE THREE THAT ARE.
    const one = request(a, W1, { kind: "script" });
    await t.pass(4);
    a.status(one, 200);
    // (A worker the tab names AFTER the request for its script was told of, status line and all.)
    const two = request(a, W2, { kind: "script" });
    await t.pass(7);
    a.status(two, 200);
    a.worker(W2);
    const four = request(a, W4, { kind: "script" });
    await t.pass(3);
    a.status(four, 204);
    await t.pass(5983);
    const lines = listOf(t);
    hold("K1", "a worker's own script that has its status line is said as that: how long ago it was asked, the status, when it came, and that its end is not told to the walk", () => script(lines, "/worker-1.js"), (got) => got.startsWith("asked 5997 ms ago in A's window") && got.endsWith(`: GET script ${W1} — status 200 after 4 ms${NOT_TOLD}`));
    hold("K2", 'it is not among the unanswered lines, and "body not ended" is not said of it', () => lines.filter((line) => line.includes(`GET script ${W1} — `)).map((line) => [line.startsWith("unanswered "), line.includes("body not ended")]), is([[false, false]]));
    hold("K3", "it is counted apart in its window's line", () => lines[0], has(", 3 of a worker's own script, whose end is not told; the browser's record: "));
    hold("K4", "and not among the unanswered, nor among those unanswered for more than three seconds", () => lines[0], has("6 requests asked, 0 ended whole, 0 failed, 3 unanswered (3 for more than 3000 ms)"));
    hold("K5", "the tab named the worker AFTER the request for its script was told of: its script all the same", () => script(lines, "/worker-2.js"), ends(`— status 200 after 7 ms${NOT_TOLD}`));
    hold("K6", "the tab named the worker by an address with a fragment: its script is known without it", () => script(lines, "/worker-4.js"), ends(`— status 204 after 3 ms${NOT_TOLD}`));
    hold("K7", 'a script the tab named no worker for, with its status line: unanswered, "body not ended", as any request', () => of(lines, "/plain.js"), has("GET script https://vault.net.example:8642/plain.js — status 200 after 1 ms, body not ended; "));
    hold("K8", 'a worker\'s own script that has NO status line: unanswered, "no status"', () => of(lines, "/worker-3.js"), has("GET script https://vault.net.example:8642/worker-3.js — no status; "));
    hold("K9", "a request of another kind for the address of a worker's script is not its script: unanswered", () => unanswered(lines).find((line) => line.includes(`GET fetch ${W1} — `)) ?? "(no such line)", has("— status 200 after 2 ms, body not ended; "));
    hold("K10", "what a step can say of its own window (`held`) has no worker's own script", () => a.held().map((one) => one.what), is([`GET script ${W3}`, `GET fetch ${W1}`, `GET script ${VAULT}/plain.js`]));
}
{
    const t = played();
    const a = t.record.window("A's window");
    const b = t.record.window("B's window");
    for (let i = 0; i < 5; i += 1) {
        a.worker(`${VAULT}/w${i}.js`);
        a.status(request(a, `${VAULT}/w${i}.js`, { kind: "script" }), 200);
        await t.pass(100);
    }
    const lines = listOf(t, { stood: b });
    hold("K11", "of a window's workers' own scripts the LAST three are listed, the oldest of them first", () => scripts(lines).map((line) => /^asked (\d+) ms ago .*\/(w\d)\.js — /.exec(line)?.slice(1).join(" ")), is(["300 w2", "200 w3", "100 w4"]));
    hold("K12", "and how many more there are is said", () => lines.find((line) => line.startsWith("and ")) ?? "(no such line)", is("and 2 more of a worker's own script in A's window, each asked earlier than those"));
    hold("K13", "where a step failed, the line of a worker's own script says whether it is of the window the step stood in", () => scripts(lines)[0], has("asked 300 ms ago in A's window, NOT where the step stood: GET script "));
}

// ------------------------------------------------------------------ L: the frame's own fetch
/** The lines of `askedAgain`; where it lets something out, one line that says so. */
const againOf = (w, again) => w.askedAgain(again).catch((e) => [`(it threw: ${e?.message ?? e})`]);
const FETCHED = "the frame that asked, fetching it itself past the browser's cache, ";
{
    const t = played();
    const a = t.record.window("A's window");
    const S = `${VAULT}/assets/worker-x.js`;
    // (A worker's own script, with its status line: not unanswered.)
    a.worker(`${VAULT}/own.js`);
    a.status(request(a, `${VAULT}/own.js`, { kind: "script" }), 200);
    const first = request(a, `${S}?v=7#top`, { kind: "script" });
    // (A request of another kind, unanswered as long.)
    request(a, TAKE);
    await t.pass(1000);
    const second = request(a, `${VAULT}/b.js`, { kind: "script" });
    const third = request(a, `${VAULT}/c.js`, { kind: "script" });
    request(a, `${VAULT}/d.js`, { kind: "script" });
    await t.pass(4000);
    // (One asked a second ago.)
    request(a, `${VAULT}/young.js`, { kind: "script" });
    await t.pass(1000);
    const names = new Map([[first, "first"], [second, "second"], [third, "third"]]);
    const askedFor = [];
    const lines = await againOf(a, async (key, url) => {
        askedFor.push([names.get(key) ?? "another", url]);
        // (The page's workers: one at the script's address, said with another fragment; one at another address; one of the page's own making.)
        if (key === first) return { status: 200, ms: 12, workers: [`${S}?v=7#other`, `${VAULT}/own.js`, "blob:x"] };
        if (key === second) return { none: true, ms: 10000, workers: [] };
        throw new Error("the frame went as it was asked");
    });
    hold("L1", "the frame's own fetch was ANSWERED: the status, after how long, and of the page's workers how many there are and how many at that script's address (a fragment apart); of the address nothing after its \"?\"", () => lines[0], is(`GET script ${S}, unanswered for 6000 ms: ${FETCHED}was answered with status 200 after 12 ms; the browser library lists 3 worker(s) of that page, 1 of them at that script's address`));
    hold("L2", "it was NOT ANSWERED within its limit; and a page with no worker is said to have none", () => lines[1], is(`GET script ${VAULT}/b.js, unanswered for 5000 ms: ${FETCHED}was NOT ANSWERED in 10000 ms; the browser library lists 0 worker(s) of that page`));
    hold("L3", "what asking THREW is said in that request's line, and the list is made to its end: how many more of kind script there are, not asked", () => lines.slice(2), is([`GET script ${VAULT}/c.js, unanswered for 5000 ms: could not ask: the frame went as it was asked`, "and 1 more unanswered of kind script, each asked later than those: not asked"]));
    hold("L4", "WHICH are asked for: the unanswered of kind script (no worker's own script, no other kind, none asked under three seconds ago), the oldest three, in turn, each by the key it was asked under and its whole address, query and all", () => askedFor, is([["first", `${S}?v=7`], ["second", `${VAULT}/b.js`], ["third", `${VAULT}/c.js`]]));
}
{
    const t = played();
    const a = t.record.window("A's window");
    const failedOne = request(a, `${VAULT}/e.js`, { kind: "script" });
    const goneOne = request(a, `${VAULT}/f.js`, { kind: "script" });
    request(a, `${VAULT}/g.js`, { kind: "script" });
    await t.pass(4000);
    const lines = await againOf(a, async (key) => (key === failedOne ? { error: "Failed to fetch", ms: 7 } : key === goneOne ? { gone: true } : { ms: 3 }));
    hold("L5", "the frame's own fetch FAILED: after how long, in the browser's words; and where the page's workers were not given, that is said", () => lines[0], is(`GET script ${VAULT}/e.js, unanswered for 4000 ms: ${FETCHED}FAILED after 7 ms: Failed to fetch; which workers the browser library lists for that page was not said`));
    hold("L6", "the frame that asked is GONE: nothing was asked of it", () => lines[1], is(`GET script ${VAULT}/f.js, unanswered for 4000 ms: the frame that asked is gone, and nothing was asked of it`));
    hold("L7", "what was given says neither a status, nor that none came, nor a failure: could not ask", () => lines[2], is(`GET script ${VAULT}/g.js, unanswered for 4000 ms: could not ask: it gave nothing that can be read`));
}
{
    const t = played();
    const a = t.record.window("A's window");
    request(a, TAKE);
    await t.pass(5000);
    let asked = 0;
    const lines = await againOf(a, async () => {
        asked += 1;
        return { gone: true };
    });
    hold("L8", "a window with no request of kind script unanswered: nothing is asked, and there is no line", () => [lines, asked], is([[], 0]));
}

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
