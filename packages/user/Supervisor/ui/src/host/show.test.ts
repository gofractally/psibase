// @vitest-environment node
// WHAT IS THIS HOST'S OWN OF A SHOW OF STORED ACTIONS (./show.ts): its number for a page that has some shown, and
// which of its requests a show's root names. (The packed record's reader and the name of a show frame's channel are
// both pages' and are held in ../shared-ui/show-record.test.ts.)
import { describe, expect, it } from "vitest";

import { Places, requestOf } from "./show";

describe("this host's number for a page that has stored actions shown, and the request a show names as its root", () => {
    it("a page has one number from its first show until it goes; another page has another; and a page that has some shown again after it went has a new one", () => {
        const places = new Places<object>();
        const [first, second] = [{}, {}];
        expect([places.of(first), places.of(second), places.of(first), places.gone(first), places.gone(first), places.of(first), places.of(second), places.gone({})]).toEqual([1, 2, 1, 1, undefined, 3, 2, undefined]);
    });

    it("the request a show names as its root is that number as this host counts its requests, and a root past what a number holds exactly names none: it is not rounded to a request of this host's", () => {
        const exact = 9007199254740991n;
        expect([0n, 1n, exact, exact + 1n, exact + 2n, 18446744073709551615n].map(requestOf)).toEqual([0, 1, Number(exact), undefined, undefined, undefined]);
    });
});
