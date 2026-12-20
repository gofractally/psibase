// TEAMS' BADGE AS HOME SHOWS IT. What the plugin says is handed to the library's stand-in for Home
// (common-lib src/badge-stand-in.ts, which IS Home's follower with the account played), and the place a notice
// leads to is held to what the page opens (site/js/ways.js `place`, `opens`).
//
// WHAT THE PLUGIN SAYS is not made up here: tests/data/badge-played.json is the text a page is handed, and the
// plugin's own host test (client-plugin/tests/badge.rs, `what_a_page_is_handed_is_the_played_file_...`) fails
// when the plugin says anything else. Two plays of the same story: signed in with a name that is its number's
// text, and with one too long for that. In each, bobby wrote to the person, carol named them in #plans, and bobby
// named them in #general with a clock that says the year 2100 (`first`); then carol wrote to them, and they saw
// #plans (`then`). And `eight`: bobby alone fills eight conversations with messages from the year 2100, after
// carol wrote to the person.
//   node --test tests/badge.test.mjs      (./build.sh test runs it; node 22.18 or later: the library is TypeScript)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";

const { placeOf } = await import("../../CommonApi/common/packages/common-lib/src/badge.ts");
const { homeStandIn } = await import("../../CommonApi/common/packages/common-lib/src/badge-stand-in.ts");
const ways = createRequire(import.meta.url)("../site/js/ways.js");
const { plays } = JSON.parse(readFileSync(new URL("./data/badge-played.json", import.meta.url), "utf8"));

/** Who bobby is in each play (carol is carol-5503 in both). */
const BOBBY = { "alice-4821": "bobby-7302", "alexandra-whitfield-4821": "bartholomew-quince-7302" };
const CAROL = "carol-5503";
/** The time of the newest block Home knows: after everything here that says a time that has come. */
const NOW = 1_800_000_500;
/** Where the app is served, for a notice's address. */
const TEAMS = "https://teams.example.org";

/** The app's channel, played: it answers `badge` with `first`, and raises what a test hands `raise`. */
const channelOf = (first) => {
    const handlers = new Set();
    return {
        call: async (method) => (assert.equal(method, "badge"), first),
        on: (event, handler) => (assert.equal(event, "badge_changed"), handlers.add(handler), () => void handlers.delete(handler)),
        raise: (said) => handlers.forEach((handler) => handler(said)),
    };
};
const said = (notices) => notices.map((notice) => [notice.title, notice.text]);

test("the played file is two plays, each of an account of its own", () => {
    assert.deepEqual(plays.map((play) => play.account).sort(), Object.keys(BOBBY).sort());
});

for (const play of plays) {
    const bobby = BOBBY[play.account];
    const as = `signed in as ${play.account}: `;

    test(`${as}the icon says how many conversations wait, a message from a year that has not come is held back, and only what arrives later is announced`, async () => {
        const channel = channelOf(play.first);
        const home = homeStandIn(channel, { account: play.account, notAfter: NOW });
        await home.settled();
        // THE PAGE STARTS: three conversations wait. The one from the year 2100 is counted and not listed.
        assert.equal(home.refused, undefined);
        assert.equal(home.count, 3);
        assert.deepEqual(said(home.notices), [
            [`${CAROL} in Garden`, "Can you look at this?"],
            [bobby, "Are you in on Friday?"],
        ]);
        assert.deepEqual(home.announced, []);

        // CAROL WRITES TO THE PERSON: four wait, and hers is announced as new. The one from 2100 never is.
        channel.raise(play.then[0]);
        assert.equal(home.refused, undefined);
        assert.equal(home.count, 4);
        assert.deepEqual(said(home.notices), [
            [CAROL, "Lunch?"],
            [`${CAROL} in Garden`, "Can you look at this?"],
            [bobby, "Are you in on Friday?"],
        ]);
        assert.deepEqual(said(home.announced), [[CAROL, "Lunch?"]]);

        // THE PERSON SEES #plans IN TEAMS: three wait, its notice is gone, and nothing is announced for that.
        channel.raise(play.then[1]);
        assert.equal(home.refused, undefined);
        assert.equal(home.count, 3);
        assert.deepEqual(said(home.notices), [
            [CAROL, "Lunch?"],
            [bobby, "Are you in on Friday?"],
        ]);
        assert.deepEqual(said(home.announced), [[CAROL, "Lunch?"]]);
    });

    test(`${as}eight messages from a year that has not come: the icon says nine, and no notice is listed or announced, carol's among them`, async () => {
        const home = homeStandIn(channelOf(play.eight), { account: play.account, notAfter: NOW });
        await home.settled();
        assert.equal(home.refused, undefined);
        assert.equal(home.count, 9);
        assert.deepEqual(said(home.notices), []);
        assert.deepEqual(home.announced, []);
    });

    test(`${as}a press on a notice opens the conversation it is about, in the team it is in`, () => {
        const [team] = play.teams;
        // The team as the page lists it: every conversation the notices here are about.
        const listed = {
            channels: ["general", "plans", "far-1", "far-2", "far-3", "far-4", "far-5", "far-6", "far-7"].map((id) => ({ id, name: id })),
            direct: [bobby, CAROL].map((account) => ({ id: `@${account}` })),
        };
        const opened = (notices) =>
            notices.map((notice) => {
                const address = placeOf(TEAMS, notice.path);
                assert.ok(address, `no address for ${notice.path}`);
                const at = ways.place(new URL(address).search, [{ id: "ffffffffffffffffffffffffffffffff" }, team]);
                assert.equal(at.team, team.id, notice.path);
                return ways.opens(listed, at.open);
            });
        assert.deepEqual(opened(play.first.notices), ["general", "plans", `@${bobby}`]);
        assert.deepEqual(opened(play.then[0].badge.notices), ["general", `@${CAROL}`, "plans", `@${bobby}`]);
        assert.deepEqual(opened(play.eight.notices), ["far-7", "far-6", "far-5", "far-4", "far-3", "far-2", "far-1", `@${bobby}`]);
    });
}
