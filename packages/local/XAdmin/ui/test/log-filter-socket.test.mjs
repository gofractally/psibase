// The log socket's filter is the page's, whenever the socket opens
// (src/log/filter-socket.ts): against a socket made here.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { filterSocket } from "../src/log/filter-socket.ts";

/** A WebSocket as the page has one: connecting until `opens()` is called. */
const socket = () => {
    const target = new EventTarget();
    const s = { readyState: 0, sent: [], send: (data) => (assert.equal(s.readyState, 1, "sent on a socket that is not open"), s.sent.push(data)), addEventListener: (...a) => target.addEventListener(...a) };
    s.opens = () => ((s.readyState = 1), target.dispatchEvent(new Event("open")));
    s.closes = () => ((s.readyState = 3), target.dispatchEvent(new Event("close")));
    return s;
};
const INFO = '{"filter":"Severity >= info"}';
const DEBUG = '{"filter":"Severity >= debug"}';

test("a socket that opens is sent the filter the page has THEN", () => {
    const filter = filterSocket("Severity >= info");
    const s = socket();
    filter.attach(s);
    assert.deepEqual(s.sent, []);
    s.opens();
    // (The node sends nothing on this socket until it has been sent a filter: the default one is sent too.)
    assert.deepEqual(s.sent, [INFO]);
});

test("a level pressed before the socket has opened is the one the socket is sent when it opens", () => {
    const filter = filterSocket("Severity >= info");
    const s = socket();
    filter.attach(s);
    // The node is far: the press comes first
    assert.equal(filter.set("Severity >= debug"), false);
    assert.deepEqual(s.sent, []);
    s.opens();
    // (The fault: the press lost, and the socket sent the filter the page had when the socket was made.)
    assert.deepEqual(s.sent, [DEBUG]);
});

test("a change on an open socket is sent at once, and a socket made after it is sent the latest", () => {
    const filter = filterSocket("Severity >= info");
    const first = socket();
    filter.attach(first);
    first.opens();
    assert.equal(filter.set("Severity >= debug"), true);
    assert.deepEqual(first.sent, [INFO, DEBUG]);
    // The connection is lost and made again
    first.closes();
    const second = socket();
    filter.attach(second);
    second.opens();
    assert.deepEqual(second.sent, [DEBUG]);
    // ... and the one that is gone is sent nothing more, when it opens late or the level changes
    filter.set("Severity >= info");
    assert.deepEqual(first.sent, [INFO, DEBUG]);
    assert.deepEqual(second.sent, [DEBUG, INFO]);
});

test("an empty filter is not sent: the node then sends nothing, which the page says", () => {
    const filter = filterSocket("");
    const s = socket();
    filter.attach(s);
    s.opens();
    assert.deepEqual(s.sent, []);
    assert.equal(filter.set(""), false);
    assert.deepEqual(s.sent, []);
});
