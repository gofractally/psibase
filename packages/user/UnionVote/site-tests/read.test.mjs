// THE PAGES' READING OF THE PLUGIN'S ANSWERS, from answers the plugin gave.
//
// fixtures/*.bin are the bytes Union Vote's client plugin answered each of the pages' queries with, in one small
// world (client-plugin/tests/live.rs, `the_pages_queries_are_answered_as_the_kept_bytes_say`, which also fails
// when the plugin no longer answers so). Here they are read as a page reads them: with the prepared queries and
// PSIO's run time that the build writes for the site (../site-queries/dist), through the page's own `itemOf`
// (../site/read.js). What is expected below is that world, written out by hand: tradeunion with members
// tkaghnhqw 12, tkbznonku 16 (the reader; its name is hashed: `#lahl5g6q6hxia`) and mhcfhrdpw 20 (hashed too:
// `#ofv5wkvollsqa`); motion 2, open, moved by mhcfhrdpw, who voted yes.
//
//   node --test packages/user/UnionVote/site-tests/read.test.mjs   (after the build wrote ../site-queries/dist)
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";

import { itemOf } from "../site/read.js";
import { pqlQuery } from "../site-queries/dist/pql-runtime.js";
import * as prepared from "../site-queries/dist/queries.js";

const bytes = (name) => new Uint8Array(fs.readFileSync(new URL(`./fixtures/${name}.bin`, import.meta.url)));
/** The answer kept as `file`, as a page that opened the query `name` is handed it. */
const read = (name, file = name, followed = true) => {
    const query = pqlQuery(prepared[name]);
    return itemOf((answer) => query.read(answer), { block: 40, pending: false, followed, answer: bytes(file) });
};
/** As JSON says it: a 64-bit number is a number here, whichever way the run time hands it over. */
const plain = (value) => JSON.parse(JSON.stringify(value, (_, v) => (typeof v === "bigint" ? Number(v) : v)));

test("the start page: the reader's unions and what waits for its vote", () => {
    const item = read("home");
    assert.equal(item.error, undefined);
    assert.equal(item.followed, true);
    const { unions, awaiting } = plain(item.data);
    assert.deepEqual(unions, [{ account: "tradeunion", number: "tradeunion", yours: 16, totalVotes: 48, needed: 25, members: [{ account: "tkaghnhqw" }, { account: "tkbznonku" }, { account: "mhcfhrdpw" }] }]);
    assert.deepEqual(awaiting, [{ id: "2", title: "Pay 500 to printer", proposer: "mhcfhrdpw", state: "open", passed: false, executed: false, closed: false, yes: 20, total: 48, needed: 25, closes: "2026-12-17T09:48:00Z", ended: "", secondsLeft: 1000 }]);
});

test("a union's page: the members with which one the reader is, and its motions", () => {
    const { union, motions } = plain(read("union").data);
    assert.deepEqual(union, {
        account: "tradeunion",
        number: "tradeunion",
        totalVotes: 48,
        needed: 25,
        period: 259200,
        governed: true,
        changes: 1,
        changed: "2026-12-01T10:00:00Z",
        yours: 16,
        members: [
            { account: "tkaghnhqw", number: "tkaghnhqw", votes: 12, you: false },
            { account: "tkbznonku", number: "#lahl5g6q6hxia", votes: 16, you: true },
            { account: "mhcfhrdpw", number: "#ofv5wkvollsqa", votes: 20, you: false },
        ],
    });
    assert.deepEqual(
        motions.map((m) => [m.id, m.title, m.yes, m.total, m.closed]),
        [["2", "Pay 500 to printer", 20, 48, false]],
    );
});

test("a motion's page: the tally, who voted, who has not, what it does, and the reader's part", () => {
    const item = read("motion");
    const { motion } = plain(item.data);
    assert.deepEqual(
        [motion.id, motion.union, motion.unionNumber, motion.proposer, motion.title, motion.state],
        ["2", "tradeunion", "tradeunion", "mhcfhrdpw", "Pay 500 to printer", "open"],
    );
    assert.deepEqual([motion.yes, motion.no, motion.total, motion.needed], [20, 0, 48, 25]);
    assert.deepEqual([motion.passed, motion.cannotPass, motion.executed, motion.closed], [false, false, false, false]);
    assert.deepEqual([motion.opened, motion.closes, motion.ended, motion.secondsLeft], ["2026-12-14T09:48:00Z", "2026-12-17T09:48:00Z", "", 1000]);
    // The reader has not voted and did not move it.
    assert.deepEqual([motion.voted, motion.youMoved], ["", false]);
    assert.deepEqual(motion.votes, [{ member: "mhcfhrdpw", number: "#ofv5wkvollsqa", yes: true, votes: 20, when: "2026-12-14T10:00:00Z" }]);
    assert.deepEqual(motion.notVoted, [
        { account: "tkaghnhqw", number: "tkaghnhqw", votes: 12, you: false },
        { account: "tkbznonku", number: "#lahl5g6q6hxia", votes: 16, you: true },
    ]);
    // The packed arguments are bytes (the page writes them as hex, in Details only).
    assert.deepEqual(
        item.data.motion.actions.map((a) => [a.sender, a.service, a.method, [...a.rawData]]),
        [["tradeunion", "tokens", "credit", [10, 11, 12]]],
    );
});

test("the members of a motion's union, and the ask page's union", () => {
    assert.deepEqual(plain(read("members").data.union), {
        account: "tradeunion",
        number: "tradeunion",
        yours: 16,
        members: [
            { account: "tkaghnhqw", number: "tkaghnhqw", votes: 12, you: false },
            { account: "tkbznonku", number: "#lahl5g6q6hxia", votes: 16, you: true },
            { account: "mhcfhrdpw", number: "#ofv5wkvollsqa", votes: 20, you: false },
        ],
    });
    assert.deepEqual(plain(read("asked").data.union), {
        period: 259200,
        totalVotes: 48,
        needed: 25,
        members: [
            { number: "tkaghnhqw", votes: 12 },
            { number: "#lahl5g6q6hxia", votes: 16 },
            { number: "#ofv5wkvollsqa", votes: 20 },
        ],
    });
});

test("an answer that is not kept current says so, and a failure is never said to be", () => {
    assert.equal(read("motion", "motion", false).followed, false);
    assert.equal(read("union", "union", true).followed, true);
    assert.equal(read("home", "home-nobody", true).followed, false);
});

test("a failure is said in words a person can be told, and nothing of the answer is shown", () => {
    // Nobody is signed in: the plugin's `not-signed-in`.
    assert.deepEqual(read("home", "home-nobody"), { error: "Sign in first.", followed: false });
    // An answer to another query than the page's, and bytes that are no answer at all: a sentence (the run
    // time's), nothing thrown, and nothing of it shown.
    const query = pqlQuery(prepared.union);
    for (const item of [read("motion", "union"), itemOf((answer) => query.read(answer), { followed: true, answer: new Uint8Array([1, 2, 3]) })]) {
        assert.deepEqual(Object.keys(item).sort(), ["error", "followed"]);
        assert.equal(item.followed, false);
        assert.equal(typeof item.error, "string");
        assert.notEqual(item.error, "");
    }
    // What the run time says of an answer from a plugin built with other definitions than the page's queries.
    assert.deepEqual(itemOf(() => ({ kind: "otherDefinitions" }), { followed: true, answer: new Uint8Array() }), { error: "Union Vote was updated. Reload this page.", followed: false });
    // A query the plugin refused whole, and a failure with no words.
    assert.deepEqual(itemOf(() => ({ kind: "refused", reason: "too deep" }), { followed: true, answer: new Uint8Array() }), { error: "too deep", followed: false });
    assert.deepEqual(itemOf(() => ({ kind: "data", data: null, errors: [] }), { followed: true, answer: new Uint8Array() }), { error: "It could not be read.", followed: false });
});
