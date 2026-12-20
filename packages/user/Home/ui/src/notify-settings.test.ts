// NOTIFICATIONS, THE SWITCHES AS THEY ARE DRAWN (notify-settings.ts): read from what is handed back, with an `el` that
// makes plain records in place of elements.
import { describe, expect, it } from "vitest";

import { BADGES_GROUP, BADGES_NAME, BADGE_DO, NOTIFY_DO, NOTIFY_NAME, NOTIFY_SWITCH, notifyRows, notifySwitch } from "./notify-settings";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof notifyRows>[0];
const all = (nodes: (Made | string)[]): Made[] => nodes.flatMap((node) => (typeof node === "string" ? [] : [node, ...all(node.kids)]));
const text = (node: Made | string): string => (typeof node === "string" ? node : node.kids.map(text).join(""));
const cls = (node: Made) => (node.attrs.class ?? "").split(" ");
const byClass = (node: Made, name: string) => all([node]).filter((one) => cls(one).includes(name));

/** An app's mark, as a record that says whose it is and under which name. */
const mark = (app: string, name: string) => ({ tag: "mark", attrs: { of: app, name }, kids: [] }) as unknown as Node;
/** The person's apps, under the names the dock lists them by: not what an app calls itself. */
const APPS = [
    { app: "wallet-app3", name: "Purse", mark: mark("wallet-app3", "Purse") },
    { app: "talk-hub2", name: "Meeting Hall", mark: mark("talk-hub2", "Meeting Hall") },
    { app: "constructor", name: "Builder", mark: mark("constructor", "Builder") },
];
const rows = (...given: Parameters<typeof notifyRows> extends [unknown, ...infer Rest] ? Rest : never) => notifyRows(el, ...given) as unknown as Made[];
const device = (state: Parameters<typeof notifySwitch>[1]) => notifySwitch(el, state, "the-id") as unknown as Made;
const switchesOf = (nodes: Made[], pressedBy: string) => nodes.filter((node) => node.attrs["data-do"] === pressedBy);

describe("the switch Notifications", () => {
    it("is one press: a button that is a switch, named Notifications, with the id it is given and nothing else to press inside it", () => {
        const made = device("on");
        expect([made.tag, made.attrs.type, made.attrs.role, made.attrs.id, made.attrs["data-do"], text(made)]).toEqual(["button", "button", "switch", "the-id", NOTIFY_DO, "Notifications"]);
        expect([NOTIFY_NAME, NOTIFY_DO]).toEqual(["Notifications", "notify"]);
        expect(all(made.kids).filter((kid) => ["button", "a", "input"].includes(kid.tag))).toEqual([]);
        expect(cls(made)).toEqual(["item", "switch-row", "notify-row"]);
    });
    it("carries a bell before its name and the switch after it; neither is read out", () => {
        const made = device("on");
        expect(made.kids.map((kid) => (typeof kid === "string" ? kid : `${kid.tag}.${cls(kid)[0]}`))).toEqual(["span.notify-mark", "div.", "span.switch"]);
        expect(byClass(made, "bell").length).toBe(1);
        expect([byClass(made, "notify-mark")[0].attrs["aria-hidden"], byClass(made, "switch")[0].attrs["aria-hidden"]]).toEqual(["true", "true"]);
    });
    it("ON is drawn on and said on; never asked and switched off are drawn off and said off, and can be pressed", () => {
        expect((["on", "ask", "off"] as const).map((state) => [device(state).attrs["aria-checked"], cls(byClass(device(state), "switch")[0]).includes("on"), "disabled" in device(state).attrs, cls(device(state)).includes("cant")])).toEqual([
            ["true", true, false, false],
            ["false", false, false, false],
            ["false", false, false, false],
        ]);
    });
    it("REFUSED: off, not to be pressed, and marked so for its shape; no sentence beside it", () => {
        const made = device("refused");
        expect([made.attrs["aria-checked"], made.attrs.disabled, made.attrs["aria-disabled"], cls(made).includes("cant"), cls(byClass(made, "switch")[0]).includes("on")]).toEqual(["false", "", "true", true, false]);
        expect(text(made)).toBe("Notifications");
    });
});

describe("the rows of Settings", () => {
    it("the device's switch stands first, in a frame of its own, with its id; then the apps' switches under their name", () => {
        const made = rows("on", APPS, undefined);
        expect(made.map((node) => (cls(node).includes("rule") ? "rule" : cls(node).includes("head") ? `head ${text(node)}` : `${node.attrs["data-do"]} ${node.attrs["data-app"] ?? node.attrs.id}`))).toEqual([
            "rule",
            `notify ${NOTIFY_SWITCH}`,
            "head Badges and alerts",
            "badge-switch wallet-app3",
            "badge-switch talk-hub2",
            "badge-switch constructor",
        ]);
        expect([BADGES_NAME, BADGE_DO, NOTIFY_SWITCH]).toEqual(["Badges and alerts", "badge-switch", "notify-switch"]);
        expect(made.find((node) => cls(node).includes("head"))?.attrs.id).toBe(BADGES_GROUP);
    });
    it("the device's switch is drawn from the state handed in", () => {
        expect((["ask", "on", "off", "refused"] as const).map((state) => switchesOf(rows(state, APPS, undefined), NOTIFY_DO).map((one) => `${one.attrs["aria-checked"]} ${"disabled" in one.attrs}`))).toEqual([["false false"], ["true false"], ["false false"], ["false true"]]);
    });
    it("A BROWSER WITH NO SUCH NOTIFICATIONS: no switch for the device, and the apps' switches as they are", () => {
        const made = rows("none", APPS, undefined);
        expect(switchesOf(made, NOTIFY_DO)).toEqual([]);
        expect(made.map((node) => (cls(node).includes("rule") ? "rule" : cls(node).includes("head") ? "head" : node.attrs["data-app"]))).toEqual(["head", "wallet-app3", "talk-hub2", "constructor"]);
    });
    it("an app's switch is one press: a button that is a switch, with the app's mark and listed name AS HOME DRAWS THEM", () => {
        const [purse, hall] = switchesOf(rows("on", APPS, undefined), BADGE_DO);
        expect([purse.tag, purse.attrs.type, purse.attrs.role, text(purse), text(hall)]).toEqual(["button", "button", "switch", "Purse", "Meeting Hall"]);
        expect([purse.kids[0], hall.kids[0]]).toEqual([
            { tag: "mark", attrs: { of: "wallet-app3", name: "Purse" }, kids: [] },
            { tag: "mark", attrs: { of: "talk-hub2", name: "Meeting Hall" }, kids: [] },
        ]);
        expect(all(purse.kids).filter((kid) => ["button", "a", "input"].includes(kid.tag))).toEqual([]);
        expect(cls(purse)).toEqual(["item", "switch-row", "badge-row"]);
    });
    it("EVERY APP'S SWITCH IS ON FROM THE START: with nothing switched off, and with no switches at all", () => {
        for (const switches of [undefined, {}]) expect(switchesOf(rows("on", APPS, switches), BADGE_DO).map((one) => [one.attrs["aria-checked"], cls(byClass(one, "switch")[0]).includes("on")])).toEqual([["true", true], ["true", true], ["true", true]]);
    });
    it("an app switched off is drawn off and said off, and no other", () => {
        expect(switchesOf(rows("on", APPS, { "talk-hub2": false }), BADGE_DO).map((one) => `${one.attrs["data-app"]} ${one.attrs["aria-checked"]} ${cls(byClass(one, "switch")[0]).includes("on")}`)).toEqual(["wallet-app3 true true", "talk-hub2 false false", "constructor true true"]);
    });
    it("the apps' switches are there whatever the device's switch says", () => {
        expect((["none", "ask", "on", "off", "refused"] as const).map((state) => switchesOf(rows(state, APPS, { "talk-hub2": false }), BADGE_DO).map((one) => one.attrs["aria-checked"]).join())).toEqual(Array(5).fill("true,false,true"));
    });
    it("NO APP: no group and no name of one; the device's switch alone, and nothing at all where the browser has none", () => {
        expect(rows("ask", [], undefined).map((node) => (cls(node).includes("rule") ? "rule" : node.attrs.id))).toEqual(["rule", NOTIFY_SWITCH]);
        expect(rows("none", [], undefined)).toEqual([]);
    });
});
