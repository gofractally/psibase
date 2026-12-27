import { describe, expect, it } from "vitest";
import { ASKERS, askersToAnswer } from "./probe-askers";

// (THE FUNCTION KNOWS NO LIST: the two names below are this file's own. `second` is no page's name.)
const TWO = ["second", "home"];
const originOf = (asker: string) => `https://${asker}.net.example`;

describe("which of its askers the sign-in probe answers", () => {
    it("framed by one asker: that one alone (no post to the other, which is not there to take it)", () => {
        expect(askersToAnswer(TWO, originOf, ["https://second.net.example"])).toEqual(["second"]);
    });
    it("framed by the dock: the dock alone", () => {
        expect(askersToAnswer(TWO, originOf, ["https://home.net.example"])).toEqual(["home"]);
    });
    it("only the page that framed it counts, not a page further up", () => {
        expect(askersToAnswer(TWO, originOf, ["https://tokens.net.example", "https://home.net.example"])).toEqual([]);
    });
    it("framed by a page that is no asker (an app, another site, a page of an asker's name on another network): nobody is answered", () => {
        expect(askersToAnswer(TWO, originOf, ["https://tokens.net.example"])).toEqual([]);
        expect(askersToAnswer(TWO, originOf, ["https://second.other.example"])).toEqual([]);
        expect(askersToAnswer(TWO, originOf, ["http://second.net.example"])).toEqual([]);
    });
    it("a browser that does not say who the parent is: each asker is posted to, each at its own exact origin", () => {
        expect(askersToAnswer(TWO, originOf, undefined)).toEqual(["second", "home"]);
        expect(askersToAnswer(TWO, originOf, [])).toEqual(["second", "home"]);
    });
});

// gofractally/psibase#3405. The front page (`www`) was listed as an asker and never asked: it is one static page that
// frames nothing. A page that never asks is not in the list of who may ask.
describe("the probe's own askers (`ASKERS`)", () => {
    it("THE FRONT PAGE IS NONE: a window of `www`'s origin that frames the probe is answered nothing", () => {
        expect(askersToAnswer(ASKERS, originOf, ["https://www.net.example"])).toEqual([]);
    });
    it("the dock is one", () => {
        expect(askersToAnswer(ASKERS, originOf, ["https://home.net.example"])).toEqual(["home"]);
    });
});
