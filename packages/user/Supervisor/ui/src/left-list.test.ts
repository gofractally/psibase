// Apps the visitor logged out of, noted by the supervisor's frame for the
// sign-in pages where their records could not be written (left-list.ts).
import { beforeEach, describe, expect, it } from "vitest";

import { namesIn, noteLeft, noteSignedOut, takeLeft, takeSignedOut } from "./left-list";

describe("the note of apps that were left", () => {
    beforeEach(() => void takeLeft());

    it("is taken once, each app once, in the order left", () => {
        noteLeft("tokens");
        noteLeft("btcwallet");
        noteLeft("tokens");
        expect(takeLeft()).toEqual(["btcwallet", "tokens"]);
        expect(takeLeft()).toEqual([]);
    });

    it("holds only names of apps", () => {
        noteLeft("Not A Name");
        noteLeft("");
        expect(takeLeft()).toEqual([]);
        expect(namesIn("tokens.<script>.www..tokens.UPPER")).toEqual(["tokens", "www"]);
        expect(namesIn(undefined)).toEqual([]);
    });
});

describe("the note of accounts that signed out of the dock", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });

    it("is taken once, each account once, and is not the note of apps", () => {
        noteSignedOut("alice");
        noteSignedOut("bob");
        noteSignedOut("alice");
        noteLeft("home");
        expect(takeSignedOut()).toEqual(["bob", "alice"]);
        expect(takeSignedOut()).toEqual([]);
        expect(takeLeft()).toEqual(["home"]);
    });

    it("holds only names", () => {
        noteSignedOut("Not A Name");
        noteSignedOut("");
        expect(takeSignedOut()).toEqual([]);
    });
});
