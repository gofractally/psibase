import { describe, expect, it } from "vitest";
import { askersToAnswer } from "./probe-askers";

const ASKERS = ["www", "home"];
const originOf = (asker: string) => `https://${asker}.net.example`;

describe("which of its askers the sign-in probe answers", () => {
    it("framed by one asker: that asker alone (no post to the other, which is not there to take it)", () => {
        expect(askersToAnswer(ASKERS, originOf, ["https://www.net.example"])).toEqual(["www"]);
    });
    it("framed by the dock: the dock alone", () => {
        expect(askersToAnswer(ASKERS, originOf, ["https://home.net.example"])).toEqual(["home"]);
    });
    it("only the page that framed it counts, not a page further up", () => {
        expect(askersToAnswer(ASKERS, originOf, ["https://tokens.net.example", "https://home.net.example"])).toEqual([]);
    });
    it("framed by a page that is no asker (an app, an asker's name on another network, an asker's host over plain http): nobody is answered", () => {
        expect(askersToAnswer(ASKERS, originOf, ["https://tokens.net.example"])).toEqual([]);
        expect(askersToAnswer(ASKERS, originOf, ["https://www.other.example"])).toEqual([]);
        expect(askersToAnswer(ASKERS, originOf, ["http://www.net.example"])).toEqual([]);
    });
    it("a browser that does not say who the parent is: each asker is posted to, each at its own exact origin", () => {
        expect(askersToAnswer(ASKERS, originOf, undefined)).toEqual(["www", "home"]);
        expect(askersToAnswer(ASKERS, originOf, [])).toEqual(["www", "home"]);
    });
});
