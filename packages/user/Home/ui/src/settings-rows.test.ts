// The rows of Settings that show and change the account's settings record (settings-rows.ts): which look is marked,
// what is said under it, and that every control is off with the reason beside it where nothing can be written.
// The elements are played: what a row is made of is read as it was asked for.
import { describe, expect, it } from "vitest";

import { LOOK_DO, SAID_OK, SETTINGS_OFF, appearanceRow, lookOf, offAttrs, offLine, saidLine } from "./settings-rows";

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
