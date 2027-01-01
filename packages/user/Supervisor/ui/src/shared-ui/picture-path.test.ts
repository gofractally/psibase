// THE BOUND ON A PICTURE'S PATH, AND ON THE ADDRESS MADE OF IT (packages/shared-ui: lib/picture-path.ts), asked of
// its two functions themselves. Nothing but that file and the test runner is imported, and no page is read.
// (The test is here because shared-ui has no test tools of its own: this package resolves `@shared` and has vitest.)
//
// THE FAULT THIS HOLDS OFF. Where a picture is comes to a page as text, and the page asks for the address it makes
// of that text as its own user. Text that is no path of a picture is written into NO PATH, and an address that a
// browser would resolve to another place than it was written under is NOT THE ONE THAT WAS WRITTEN.
import { describe, expect, it } from "vitest";

import { staysAsWritten, writtenPicturePath } from "@shared/lib/picture-path";

const ALICE = "/avatar/alice";
/** A block a picture was last seen to change in. */
const BLOCK = 812;
/** The thirteen characters after the `#` in the name of an account whose name does not fit its number. */
const HASHED = "lahl5g6q6hxia";
/** A path of 256 characters: the longest there is. */
const LONGEST = `/${"a".repeat(255)}`;
/** The profiles service's site as an app's page asks it, through the page's own host: what a path is written under. */
const DOOR = "https://shop.network.test/proxy/profiles";

/** Paths, and each as an address writes it. */
const WRITTEN: [what: string, picture: string, pictureBlock: number | undefined, written: string][] = [
    ["the plain path: the `/` between its parts stays", ALICE, undefined, ALICE],
    ["block 0: the plain path", ALICE, 0, ALICE],
    ["a block that is not 0: the path's one query", ALICE, BLOCK, `${ALICE}?v=${BLOCK}`],
    ["an account whose name does not fit its number: `#` and thirteen characters", `/avatar/#${HASHED}`, BLOCK, `/avatar/%23${HASHED}?v=${BLOCK}`],
    ["a `?`, a `%` and a space in a part: no query of its own, and no second encoding", "/avatar/a?v=9&b%41 c", BLOCK, `/avatar/a%3Fv%3D9%26b%2541%20c?v=${BLOCK}`],
    ["256 characters", LONGEST, undefined, LONGEST],
];

describe("a picture's path, written as an address writes it", () => {
    it.each(WRITTEN)("A PATH (%s)", (_what, picture, pictureBlock, written) => {
        expect(writtenPicturePath(picture, pictureBlock)).toBe(written);
    });

    it.each([
        ["two slashes at its start, which begin a host", "//host/x"],
        ["a backslash, which a browser reads as a slash", "/\\host/x"],
        ["backslashes and no slash", "\\\\host\\x"],
        ["an address with a scheme", "https://evil.example/x"],
        ["no slash at its start", ALICE.slice(1)],
        ["a control character", "/avatar/ali\u0000ce"],
        ["257 characters", `${LONGEST}a`],
        ["a part that cannot be written as an address: one half of a character pair, alone", "/avatar/\ud800"],
    ])("NO PATH (%s)", (_what, picture) => {
        expect(writtenPicturePath(picture, BLOCK)).toBeUndefined();
    });
});

describe("an address, once a browser resolves it", () => {
    it.each(WRITTEN)("THE ONE THAT WAS WRITTEN (%s, under the site)", (_what, _picture, _pictureBlock, written) => {
        expect(staysAsWritten(`${DOOR}${written}`)).toBe(true);
    });

    it.each([
        ["a part `..`", "/../tokens/x"],
        ["a part `..` in its encoded form, which a browser reads as the same", "/%2e%2e/tokens/x"],
    ])("NOT THE ONE THAT WAS WRITTEN (%s: it is resolved away, and the address is another app's)", (_what, path) => {
        expect(staysAsWritten(`${DOOR}${path}`)).toBe(false);
    });

    it("text that is no whole address (a path, with no site before it) is not an address that was written", () => {
        expect(staysAsWritten(ALICE)).toBe(false);
    });
});
