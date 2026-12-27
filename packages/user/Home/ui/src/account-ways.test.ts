// THE ACCOUNT'S PANEL, ITS WAYS TO ANOTHER ACCOUNT, AS THEY ARE DRAWN (account-ways.ts): read from what it hands
// back, with an `el` that makes plain records in place of elements (as net-panel.test.ts reads the network's panel).
import { beforeEach, describe, expect, it } from "vitest";

import { accountWayRows } from "./account-ways";
import { isNetworksOwn, mayFrame } from "./arrive";
import { INVITE_APP } from "./asks";
import { OWNED_AUTH, SHARED_AUTH, type Standing, makeAccountWays, menuOffers } from "./roles-hooks";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof accountWayRows>[0];

/** Where each account stands, as the dock has kept the chain's answers (main.ts `standings`): none, until the chain has said. */
const standings = new Map<string, Standing>();
/** The dock's rule for a page of an app that is in nobody's list, as main.ts `mayShow` asks it: by where its account stands. */
const framed = (app: string) => mayFrame({ app, inDock: false, networksOwn: isNetworksOwn({ listed: false, offered: menuOffers(app), standing: standings.get(app) }) });
const drawn = (inviteListed = true) => accountWayRows(el, { inviteListed, make: makeAccountWays(), framed }) as unknown as Made[];
/** Each row as a person reads it: its words; a rule as a dash. */
const read = (rows: Made[]) => rows.map((row) => (row.attrs.class === "rule" ? "-" : row.kids.join("")));
const OURS: Standing = { there: true, producers: true };

describe("the rows that make an account, in the account's panel as it is drawn (account-ways accountWayRows)", () => {
    beforeEach(() => standings.clear());

    it("WHILE THE CHAIN HAS NOT SAID where a row's service stands, the row is NOT THERE; the other ways are, as they were (with the Invite app, and without)", () => {
        expect([read(drawn()), read(drawn(false))]).toEqual([["Log in to another account", "-", "＋ Create a new account"], ["Log in to another account"]]);
    });

    it("THE ANSWER COMES, and the producers speak for the service: its row is there from then on, IN ITS PLACE before the others, and only that row", () => {
        const seen = [read(drawn())];
        standings.set(SHARED_AUTH, OURS);
        seen.push(read(drawn()));
        standings.set(OWNED_AUTH, OURS);
        seen.push(read(drawn()));
        expect(seen).toEqual([
            ["Log in to another account", "-", "＋ Create a new account"],
            ["＋ New shared account", "Log in to another account", "-", "＋ Create a new account"],
            ["＋ New account", "＋ New shared account", "Log in to another account", "-", "＋ Create a new account"],
        ]);
    });

    it("A NETWORK THAT HAS NO SUCH SERVICE, and one where somebody else speaks for an account of that name: no row for it, whatever the list offers", () => {
        standings.set(SHARED_AUTH, { there: false, producers: false });
        standings.set(OWNED_AUTH, { there: true, producers: false });
        const neither = read(drawn());
        standings.set(OWNED_AUTH, OURS);
        expect([neither, read(drawn())]).toEqual([["Log in to another account", "-", "＋ Create a new account"], ["＋ New account", "Log in to another account", "-", "＋ Create a new account"]]);
    });

    it("a row that is drawn is the button the dock's press reads: the row's own id, and nothing of the app", () => {
        for (const row of makeAccountWays()) standings.set(row.app, OURS);
        const rows = drawn();
        expect(rows.slice(0, 2)).toEqual(makeAccountWays().map((row) => ({ tag: "button", attrs: { class: "item make", type: "button", id: row.id, "data-do": "make-account", "data-make": row.id }, kids: [row.label] })));
        expect(rows.slice(2)).toEqual([
            { tag: "button", attrs: { class: "item dim", type: "button", "data-do": "switch" }, kids: ["Log in to another account"] },
            { tag: "div", attrs: { class: "rule" }, kids: [] },
            { tag: "button", attrs: { class: "item dim", type: "button", id: "me-new-account", "data-open": INVITE_APP, "data-path": "/" }, kids: ["＋ Create a new account"] },
        ]);
    });
});
