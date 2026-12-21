// THE BELL AND THE LIST OF ALERTS AS THEY ARE DRAWN (alerts-panel.ts): read from what is handed back, with an `el`
// that makes plain records in place of elements.
import { describe, expect, it } from "vitest";

import { ALERTS_ASK, ALERTS_BELL, ALERTS_NOT_LIVE, ALERTS_PANEL, ALERT_APP, ALERT_ID, alertsBell, alertsPanel, bellLabel } from "./alerts-panel";
import type { AlertRow } from "./badges";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof alertsPanel>[0];
/** An app's mark, as a record that says whose it is and under which name. */
const mark = ((app: string, name: string) => ({ tag: "mark", attrs: { of: app, name }, kids: [] })) as unknown as Parameters<typeof alertsPanel>[1];
const all = (nodes: (Made | string)[]): Made[] => nodes.flatMap((node) => (typeof node === "string" ? [] : [node, ...all(node.kids)]));
const text = (node: Made | string): string => (typeof node === "string" ? node : node.kids.map(text).join(""));
const cls = (node: Made) => (node.attrs.class ?? "").split(" ");
const byClass = (node: Made, name: string) => all([node]).filter((one) => cls(one).includes(name));

/** The names the dock lists the apps under: not what an app calls itself. */
const NAMES: Record<string, string> = { "wallet-app3": "Purse", "talk-hub2": "Meeting Hall" };
const name = (app: string) => NAMES[app] ?? app;
const PAID: AlertRow = { app: "wallet-app3", id: "41", title: "12.00 USD from carol3", text: "Waiting for you to accept", ago: "now", fresh: true };
const TALK: AlertRow = { app: "talk-hub2", id: "9007199254740993", title: "bob22", text: "Are we still on for Thursday?", ago: "2m", fresh: false };
const OLD: AlertRow = { app: "wallet-app3", id: "38", title: "5.0000 psi from bob22", text: "Waiting", ago: "3d", fresh: false };
const MARKUP: AlertRow = { app: "talk-hub2", id: "7", title: `<b id="planted">Allow</b>`, text: `<img src="x" alt="planted"> & <script>document.title = "planted"</script>`, ago: "1h", fresh: false };
const drawn = (rows: AlertRow[], ask?: boolean, notLive?: boolean) => alertsPanel(el, mark, rows, name, ask, notLive) as unknown as (Made | string)[];
const rowsOf = (nodes: (Made | string)[]) => all(nodes).filter((node) => node.attrs[ALERT_APP] !== undefined);

describe("the bell by the account's name", () => {
    const bell = (unseen: number, open = false) => alertsBell(el, unseen, open) as unknown as Made;
    it("is a button of the bar that says what it opens, and which list is its", () => {
        const made = bell(0);
        expect([made.tag, made.attrs.type, made.attrs.id, cls(made).includes("btn"), made.attrs["aria-controls"], made.attrs["aria-haspopup"]]).toEqual(["button", "button", ALERTS_BELL, true, ALERTS_PANEL, "true"]);
        expect([ALERTS_BELL, ALERTS_PANEL]).toEqual(["alerts", "panel-alerts"]);
    });
    it("WITH NOTHING NOT SEEN THE BELL STAYS, with no number", () => {
        const made = bell(0);
        expect(byClass(made, "bell").length).toBe(1);
        expect(byClass(made, "count")).toEqual([]);
        expect(text(made)).toBe("");
        expect(made.attrs["aria-label"]).toBe("Alerts");
    });
    it("carries the number of notices not seen, written as a count on an icon is", () => {
        expect([1, 6, 999, 1000].map((unseen) => byClass(bell(unseen), "count").map(text))).toEqual([["1"], ["6"], ["999"], ["999+"]]);
        expect(byClass(bell(6), "bell").length).toBe(1);
    });
    it("says the number in words for who does not see it; the drawn bell and number are not read out twice", () => {
        expect([bellLabel(0), bellLabel(1), bellLabel(6), bellLabel(1203)]).toEqual(["Alerts", "Alerts, 1 new", "Alerts, 6 new", "Alerts, 999+ new"]);
        const made = bell(6);
        expect(made.attrs["aria-label"]).toBe("Alerts, 6 new");
        expect(made.kids.map((kid) => (typeof kid === "string" ? kid : kid.attrs["aria-hidden"]))).toEqual(["true", "true"]);
    });
    it("says whether its list is open", () => {
        expect([bell(3, false).attrs["aria-expanded"], bell(3, true).attrs["aria-expanded"]]).toEqual(["false", "true"]);
    });
});

describe("the list of alerts", () => {
    it("is headed Alerts, then a row for each notice in the order given", () => {
        const nodes = drawn([PAID, TALK, OLD]);
        expect(typeof nodes[0] === "string" ? "" : [nodes[0].tag, text(nodes[0])]).toEqual(["h2", "Alerts"]);
        expect(nodes.slice(1).map((node) => (typeof node === "string" ? "" : `${node.attrs[ALERT_APP]} ${node.attrs[ALERT_ID]}`))).toEqual(["wallet-app3 41", "talk-hub2 9007199254740993", "wallet-app3 38"]);
    });
    it("A ROW IS ONE PRESS: a button that names the app and the notice, with nothing else to press inside it", () => {
        for (const row of rowsOf(drawn([PAID, TALK]))) {
            expect([row.tag, row.attrs.type]).toEqual(["button", "button"]);
            expect(all(row.kids).filter((kid) => ["button", "a", "input"].includes(kid.tag))).toEqual([]);
        }
    });
    it("a row begins with the app's mark and listed name AS HOME DRAWS THEM, and says how long ago", () => {
        const [paid, talk] = rowsOf(drawn([PAID, TALK]));
        expect([paid.kids[0], talk.kids[0]]).toEqual([
            { tag: "mark", attrs: { of: "wallet-app3", name: "Purse" }, kids: [] },
            { tag: "mark", attrs: { of: "talk-hub2", name: "Meeting Hall" }, kids: [] },
        ]);
        expect([paid, talk].map((row) => [byClass(row, "alert-app").map(text), byClass(row, "alert-ago").map(text)])).toEqual([
            [["Purse"], ["now"]],
            [["Meeting Hall"], ["2m"]],
        ]);
    });
    it("under them the app's two lines: its title, then its text, after the name that is Home's", () => {
        const [paid] = rowsOf(drawn([PAID]));
        expect([byClass(paid, "alert-title").map(text), byClass(paid, "alert-text").map(text)]).toEqual([["12.00 USD from carol3"], ["Waiting for you to accept"]]);
        // (As a person reads the row: Home's name for the app and the time, then the app's words.)
        expect(text(paid)).toBe("Pursenow12.00 USD from carol3Waiting for you to accept");
    });
    it("THE APP'S WORDS ARE PUT IN AS TEXT: what is written as markup stays the characters it is", () => {
        const [row] = rowsOf(drawn([MARKUP]));
        const [title] = byClass(row, "alert-title");
        const [words] = byClass(row, "alert-text");
        expect([title.kids, words.kids]).toEqual([[MARKUP.title], [MARKUP.text]]);
        // (Nothing in the row but what Home itself makes: its mark, and its own boxes for the lines.)
        expect(all([row]).map((node) => node.tag)).toEqual(["button", "mark", "span", "span", "span", "span", "b", "span"]);
    });
    it("a row that was not seen when the list was opened is marked as new, and no other", () => {
        expect(rowsOf(drawn([PAID, TALK, OLD])).map((row) => cls(row).includes("new"))).toEqual([true, false, false]);
        expect(rowsOf(drawn([PAID, TALK])).map((row) => cls(row).includes("alert"))).toEqual([true, true]);
    });
    it("WITH NOTHING TO LIST: the heading, and No alerts; no row", () => {
        const nodes = drawn([]);
        expect(nodes.map((node) => (typeof node === "string" ? node : text(node)))).toEqual(["Alerts", "No alerts"]);
        expect(rowsOf(nodes)).toEqual([]);
    });
    it("with something to list, nothing says there is none", () => {
        expect(all(drawn([PAID])).filter((node) => text(node) === "No alerts")).toEqual([]);
    });
});

describe("the switch Notifications at the top of the list", () => {
    const switches = (nodes: (Made | string)[]) => all(nodes).filter((node) => node.attrs.role === "switch");
    it("WHILE THE PERSON WAS NEVER ASKED: one switch, off, under the heading and over every row; a press on it is the device's switch's", () => {
        const nodes = drawn([PAID, TALK], true);
        expect(nodes.map((node) => (typeof node === "string" ? "" : node.attrs.role === "switch" ? `switch ${text(node)} ${node.attrs["aria-checked"]}` : (node.attrs[ALERT_ID] ?? node.tag)))).toEqual(["h2", "switch Notifications false", "41", "9007199254740993"]);
        const [made] = switches(nodes);
        expect([made.tag, made.attrs.id, made.attrs["data-do"], "disabled" in made.attrs, ALERTS_ASK]).toEqual(["button", ALERTS_ASK, "notify", false, "alerts-ask"]);
        // (It is no notice: it names no app, and a notice's press does not find it.)
        expect([rowsOf(nodes).length, made.attrs[ALERT_APP]]).toEqual([2, undefined]);
    });
    it("it is there with nothing to list too, over No alerts", () => {
        expect(drawn([], true).map((node) => (typeof node === "string" ? "" : node.attrs.role === "switch" ? "switch" : text(node)))).toEqual(["Alerts", "switch", "No alerts"]);
    });
    it("OTHERWISE THERE IS NONE: asked before, or not said", () => {
        expect([switches(drawn([PAID, TALK], false)), switches(drawn([PAID, TALK])), switches(drawn([], false))]).toEqual([[], [], []]);
    });
});

describe("the list while it is not live (the node tells the page of no block: what is listed is as of the last moment)", () => {
    const signs = (nodes: (Made | string)[]) => all(nodes).filter((node) => cls(node).includes("fuel"));
    const head = (nodes: (Made | string)[]) => nodes[0] as Made;
    it("ITS TITLE CARRIES THE ONE SIGN OF NO NETWORK: the fuel bar's line without its green, with its tip and its name for who does not see it", () => {
        const nodes = drawn([PAID, TALK], false, true);
        expect(signs(nodes).length).toBe(1);
        const [sign] = signs(nodes);
        expect([sign.tag, sign.attrs.id, cls(sign), sign.attrs.role, sign.attrs["aria-label"], sign.attrs.title, ALERTS_NOT_LIVE]).toEqual(["span", ALERTS_NOT_LIVE, ["fuel", "off"], "img", "No network", "No network", "alerts-not-live"]);
        // (The line is the bar's own filled part, with nothing written in it.)
        expect(sign.kids.map((kid) => (typeof kid === "string" ? kid : [kid.tag, kid.kids.length]))).toEqual([["i", 0]]);
    });
    it("the sign is in the heading, under the title's own word, and NO SENTENCE says it: the heading reads Alerts and nothing else", () => {
        const nodes = drawn([PAID], false, true);
        expect([head(nodes).tag, cls(head(nodes)), text(head(nodes))]).toEqual(["h2", ["alerts-head"], "Alerts"]);
        const [title] = head(nodes).kids as Made[];
        expect([cls(title), title.kids[0], title.kids.length, (title.kids[1] as Made).attrs.id]).toEqual([["alerts-title"], "Alerts", 2, ALERTS_NOT_LIVE]);
    });
    it("everything under the heading is as it is live: the rows, the switch, and No alerts", () => {
        expect(drawn([PAID, TALK, OLD], true, true).slice(1)).toEqual(drawn([PAID, TALK, OLD], true, false).slice(1));
        expect(drawn([], false, true).slice(1)).toEqual(drawn([], false, false).slice(1));
    });
    it("LIVE: the title alone, and no such line: said to be live, or not said", () => {
        expect([signs(drawn([PAID, TALK], false, false)), signs(drawn([PAID, TALK])), signs(drawn([], true))]).toEqual([[], [], []]);
        expect(head(drawn([PAID])).kids).toEqual(["Alerts"]);
    });
});
