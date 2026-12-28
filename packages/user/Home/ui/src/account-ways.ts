// THE ACCOUNT'S PANEL, ITS WAYS TO ANOTHER ACCOUNT, AS THEY ARE DRAWN (main.ts `mePanel`; the mock's menu:
// account-menu-mock.ts). Which rows, with which words and in which order, is desk.ts `accountWays`. Which of the rows
// that make an account under an auth service are there is roles-hooks.ts `makeWaysDrawn`: ONLY THOSE WHOSE PAGE THE
// DOCK WOULD FRAME as things are known now, so that a network without such a service has no such row, and a row is
// never one whose press ends at the dock's line that there is no such app.
//
// Built with the dock's own `el`, handed in: this file touches no page, and is tested without one.
import { INVITE_APP } from "./asks";
import { accountWays } from "./desk";
import { type MakeWay, makeWaysDrawn } from "./roles-hooks";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

export type WaysDrawn = {
    /** Whether the store lists the Invite app: its first page makes a new account. */
    inviteListed: boolean;
    /** The rows that make an account under an auth service: the one list (roles-hooks.ts `makeAccountWays`). */
    make: MakeWay[];
    /** Whether the dock would frame a page of `app` as things are known now (main.ts `mayShow`). */
    framed: (app: string) => boolean;
};

export const accountWayRows = (el: El, ways: WaysDrawn): Node[] =>
    accountWays(ways.inviteListed, makeWaysDrawn(ways.make, ways.framed)).map((row) =>
        row.way === "rule"
            ? el("div", { class: "rule" })
            : row.way === "make"
              ? // (An auth service's own page that makes an account, in the stage: main.ts `make-account`.)
                el("button", { class: "item make", type: "button", id: row.id, "data-do": "make-account", "data-make": row.id }, row.label)
              : row.way === "log-in"
                ? el("button", { class: "item dim", type: "button", "data-do": "switch" }, row.label)
                : el("button", { class: "item dim", type: "button", id: "me-new-account", "data-open": INVITE_APP, "data-path": "/" }, row.label),
    );
