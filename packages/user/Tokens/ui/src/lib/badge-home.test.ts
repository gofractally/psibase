import { readFileSync } from "node:fs";
import { matchPath } from "react-router-dom";
import { describe, expect, it } from "vitest";

import { homeStandIn } from "../../../../CommonApi/common/packages/common-lib/src/badge-stand-in";
import { placeOf } from "../../../../CommonApi/common/packages/common-lib/src/badge";
import { WAITING_ROUTE } from "./waiting-place";

// THE WALLET'S BADGE AS HOME WOULD SHOW IT: the library's stand-in for Home
// (common-lib's badge-stand-in.ts, which is Home's own follower) is handed
// what the wallet's client plugin says. The values are the plugin's own,
// as its test wrote them for a page (src/fixtures/badge.json, kept by
// client-plugin/tests/badge.rs and held there to what the plugin says now):
// the answer to `badge` while two transfers wait for alice, and what
// `badge_changed` carries when a third arrives.
//
// The fault each test was seen to fail with is named above it.

type Said = { count: number; notices: { id: string; title: string; path: string; at: number }[] };
const kept = JSON.parse(readFileSync(new URL("../fixtures/badge.json", import.meta.url), "utf8")) as {
    account: string;
    answer: Said;
    changed: { badge: Said };
};

/** The wallet's address, as Home knows an app's. */
const WALLET = "https://tokens.example.org";
/** The time of the newest block Home knows: no earlier than the newest transfer in the file. */
const NOW = Math.max(...kept.changed.badge.notices.map((n) => n.at));

/** The wallet's plugin channel, played: it answers `badge` with the kept answer; `raise` is its `badge_changed`. */
const channel = () => {
    const asked: string[] = [];
    const handlers: ((payload: never) => void)[] = [];
    return {
        asked,
        call: (async (method: string) => {
            asked.push(method);
            return kept.answer;
        }) as never,
        on: ((event: string, handler: (payload: never) => void) => {
            if (event === "badge_changed") handlers.push(handler);
            return () => {};
        }) as never,
        raise: () => handlers.forEach((told) => told(kept.changed as never)),
    };
};

describe("the wallet's badge, as Home's stand-in shows what the plugin says", () => {
    // FAULT SEEN RED (in the plugin, the file written again): the amounts
    // counted and not the transfers.
    // (The ORDER shown is the reader's own doing, which lists by id whatever
    // order a plugin says: that the plugin says the newest first is held by
    // its own test, not here.)
    it("shows how many transfers wait, and a notice for each, the newest first", async () => {
        const plugin = channel();
        const home = homeStandIn(plugin, { account: kept.account, notAfter: NOW });
        await home.settled();
        expect(home.refused).toBeUndefined();
        expect(plugin.asked).toEqual(["badge"]);
        expect(home.count).toBe(2);
        expect(home.notices.map((n) => n.title)).toEqual(["carol sent you 0.0001 psi", "bob sent you 2.5000 psi"]);
        expect(home.notices.map((n) => n.text)).toEqual(["Waiting for you to accept", "Waiting for you to accept"]);
        // (Held exactly: a transfer's number is past what a JavaScript number holds.)
        expect(home.notices.map((n) => n.id)).toEqual([7730941433447710721n, 7730941175749672961n]);
        // What was there before Home first looked is not news.
        expect(home.announced).toEqual([]);

        // A third transfer arrives: the count follows, and that one is announced, once.
        plugin.raise();
        expect(home.refused).toBeUndefined();
        expect(home.count).toBe(3);
        expect(home.notices.map((n) => n.title)).toEqual([
            "dave sent you 12.0000 psi",
            "carol sent you 0.0001 psi",
            "bob sent you 2.5000 psi",
        ]);
        expect(home.announced.map((n) => n.title)).toEqual(["dave sent you 12.0000 psi"]);
        expect(plugin.asked).toEqual(["badge"]);
        home.stop();
    });

    // FAULTS SEEN RED (in the plugin, the file written again): every notice
    // with the list's address; every notice with the newest transfer's
    // place. In the page: the route is not "waiting/:id".
    it("leads each notice to its own transfer's place, inside the wallet's own address", async () => {
        const plugin = channel();
        const home = homeStandIn(plugin, { account: kept.account, notAfter: NOW });
        await home.settled();
        plugin.raise();
        expect(home.notices.length).toBe(3);
        for (const notice of home.notices) {
            const address = placeOf(WALLET, notice.path);
            expect(address).toBe(`${WALLET}/waiting/${notice.id}`);
            // The page owns that place, and reads the transfer's number from it.
            const there = matchPath(`/${WAITING_ROUTE}`, new URL(address!).pathname);
            expect(there?.params.id).toBe(notice.id.toString());
        }
        expect(new Set(home.notices.map((n) => n.path)).size).toBe(3);
        home.stop();
    });
});
