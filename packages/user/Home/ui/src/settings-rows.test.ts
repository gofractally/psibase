// The rows of Settings that show and change the account's settings record (settings-rows.ts): which look is marked,
// what is said under it, and that every control is off with the reason beside it where nothing can be written.
// The elements are played: what a row is made of is read as it was asked for.
import { describe, expect, it } from "vitest";

import { noHomeSettings } from "./settings-record";
import { ANEW_WORDS, LOOK_DO, SAID_OK, SETTINGS_OFF, anewQuestion, anewRow, appearanceRow, lookOf, offAttrs, offLine, saidLine } from "./settings-rows";

/** An element as it was asked for: its tag, its attributes, and what is in it. */
type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as never;
const made = (node: Node) => node as unknown as Made;
const all = (of: Made): Made[] => [of, ...of.kids.flatMap((kid) => (typeof kid === "string" ? [] : all(kid)))];
const buttons = (row: Node) => all(made(row)).filter((one) => one.tag === "button");
const textOf = (of: Made): string => of.kids.map((kid) => (typeof kid === "string" ? kid : textOf(kid))).join("");
const WHY = "A newer version wrote them.";

describe("how things look", () => {
    it("the look that was chosen holds; one that was never chosen is Auto", () => {
        expect([lookOf({ appearance: "dark" }), lookOf({ appearance: "light" }), lookOf({ appearance: "auto" }), lookOf({}), lookOf(undefined)]).toEqual(["dark", "light", "auto", "auto", "auto"]);
    });

    it("three choices in their order, each pressed by its own word, and only the one that holds is marked", () => {
        const drawn = (settings: Parameters<typeof appearanceRow>[1]) => buttons(appearanceRow(el, settings, undefined)).map((button) => [textOf(button), button.attrs["data-do"], button.attrs["aria-checked"]]);
        expect(drawn({ appearance: "light" })).toEqual([["Dark", `${LOOK_DO}dark`, "false"], ["Auto", `${LOOK_DO}auto`, "false"], ["Light", `${LOOK_DO}light`, "true"]]);
        expect([drawn({ appearance: "dark" }), drawn({}), drawn(undefined)].map((row) => row.map(([, , on]) => on))).toEqual([["true", "false", "false"], ["false", "true", "false"], ["false", "true", "false"]]);
    });

    it("under them, what the look that holds means", () => {
        const under = (settings: Parameters<typeof appearanceRow>[1]) => textOf(all(made(appearanceRow(el, settings, undefined))).find((one) => one.tag === "small")!);
        expect([under({ appearance: "dark" }), under({ appearance: "light" }), under({ appearance: "auto" }), under({})]).toEqual(["Dark, in every app", "Light, in every app", "As this device is set, in every app", "As this device is set, in every app"]);
    });
});

describe("where nothing can be written", () => {
    it("each of the three choices is off and names the reason's line; where the settings can be written none is", () => {
        const off = buttons(appearanceRow(el, { appearance: "light" }, WHY)).map((button) => [button.attrs.disabled, button.attrs["aria-describedby"], button.attrs["aria-checked"]]);
        expect(off).toEqual([["", SETTINGS_OFF, "false"], ["", SETTINGS_OFF, "false"], ["", SETTINGS_OFF, "true"]]);
        expect(buttons(appearanceRow(el, { appearance: "light" }, undefined)).map((button) => ["disabled" in button.attrs, "aria-describedby" in button.attrs])).toEqual([[false, false], [false, false], [false, false]]);
    });

    it("the reason is one line under the id the controls name; there is no such line while the settings can be written", () => {
        expect(offLine(el, WHY).map((line) => [made(line).tag, made(line).attrs.id, made(line).attrs.role, textOf(made(line))])).toEqual([["p", SETTINGS_OFF, "status", WHY]]);
        expect([offLine(el, undefined), offAttrs(undefined), offAttrs(WHY)]).toEqual([[], {}, { disabled: "", "aria-describedby": SETTINGS_OFF }]);
    });
});

describe("a change that was not kept", () => {
    it("is said in its own words, with one press after them that takes them away", () => {
        const said = saidLine(el, "Not changed: choose again.").map(made);
        expect(said.map((one) => [one.tag, textOf(one), one.attrs["data-do"]])).toEqual([["p", "Not changed: choose again.", undefined], ["button", "OK", SAID_OK]]);
    });
});

describe("starting with new settings", () => {
    it("one press under the reason where it is offered, none where it is not; while the write is on its way it says so and takes no press", () => {
        const shown = (offered: boolean, busy: boolean) => anewRow(el, offered, busy).map((node) => [made(node).tag, textOf(made(node)), made(node).attrs]);
        expect([shown(false, false), shown(false, true)]).toEqual([[], []]);
        expect(shown(true, false)).toEqual([["button", "Start with new settings", { class: "press", type: "button", id: "settings-anew", "data-do": "settings-anew" }]]);
        expect(shown(true, true)).toEqual([["button", "Starting…", { class: "press", type: "button", id: "settings-anew", "data-do": "settings-anew", disabled: "", "aria-busy": "true" }]]);
    });

    it("Home's question names every thing the settings hold, one line each, and what stays", () => {
        // What the record holds (its members after `v`), each with the line that says it as Settings and the home screen name it.
        const LINE_OF: Record<string, string> = {
            appearance: "Appearance",
            launcher: "How your home screen is arranged",
            reach: "Apps that may reach you when closed",
            media: "Apps that may use camera and microphone",
            asks: "Apps blocked from asking for approvals",
            hosts_refused: "Hosts you did not allow",
        };
        const question = made(anewQuestion(el));
        const lines = all(question).filter((one) => one.tag === "li").map(textOf);
        expect([...lines].sort()).toEqual(Object.keys(noHomeSettings()).filter((member) => member !== "v").map((member) => LINE_OF[member]).sort());
        expect(lines).toEqual(["Appearance", "How your home screen is arranged", "Apps that may reach you when closed", "Apps that may use camera and microphone", "Apps blocked from asking for approvals", "Hosts you did not allow"]);
        const said = all(question).filter((one) => one.tag === "p").map(textOf);
        expect(said).toEqual(["What was kept for this account cannot be read. New settings take its place:", "Your accounts, your apps and your files stay as they are."]);
        // What goes is listed between the two: under its lead, and before what stays.
        expect(question.kids.map((kid) => (kid as Made).tag)).toEqual(["h2", "p", "ul", "p", "div"]);
    });

    it("the question is a dialog named by its title, with Cancel first, holding the keyboard, and ONE primary press that starts anew", () => {
        const question = made(anewQuestion(el));
        const title = all(question).find((one) => one.tag === "h2")!;
        expect([question.tag, question.attrs.id, question.attrs["aria-labelledby"], title.attrs.id, textOf(title)]).toEqual(["dialog", "settings-anew-ask", title.attrs.id, "settings-anew-ask-title", "Start with new settings?"]);
        expect(all(question).filter((one) => one.tag === "button").map((button) => [textOf(button), button.attrs["data-do"], button.attrs.class, "autofocus" in button.attrs, button.attrs.type])).toEqual([
            ["Cancel", "settings-anew-no", "press quiet", true, "button"],
            ["Start with new settings", "settings-anew-yes", "press", false, "button"],
        ]);
    });

    it("what is said when somebody wrote meanwhile, and when it could not be done", () => {
        expect([ANEW_WORDS.changed, ANEW_WORDS.failed("The vault is locked.")]).toEqual([
            "Your settings were changed from somewhere else just now, so nothing was started anew. They are shown as they are.",
            "New settings were not started: The vault is locked.",
        ]);
    });
});
