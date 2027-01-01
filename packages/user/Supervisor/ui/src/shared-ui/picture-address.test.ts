// THE ADDRESS OF A PICTURE THAT WAS HANDED TO A PAGE (packages/shared-ui: lib/pictures.ts `pictureAddress`, held to
// the bound of lib/picture-path.ts), asked of the function itself on a page of happy-dom.
// (The test is here for the reason avatar.test.ts says: shared-ui has no test tools of its own.)
//
// THE FAULT THIS HOLDS OFF. Where a picture is comes to a page as text, and the page asks for the address it makes
// of that text as its own user. Text that is no path of a picture, or that a browser would resolve to another place
// than it was written under, has NO ADDRESS: nothing is asked for it, and who draws the picture draws as for an
// account that has none (avatar.test.ts).
//
// ON BOTH ROADS OF `proxyUrl` (common-lib): an app's page asks through its own host (`/proxy/profiles/...`), and a
// page of the node's own (`x-admin`) asks the profiles service's host itself.
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { pictureAddress } from "@shared/lib/pictures";

const happy = () => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;
let was = "";
beforeEach(() => void (was = window.location.href));
afterEach(() => happy().setURL(was));

/** A page, and the profiles service's site as that page asks it: what a picture's path is written under. */
const ROADS: [name: string, page: string, door: string][] = [
    ["an app's page, through its own host", "https://shop.network.test", "https://shop.network.test/proxy/profiles"],
    ["a page of the node's own, at the service's host", "https://x-admin.network.test", "https://profiles.network.test"],
];
const ALICE = "/avatar/alice";
/** A block a picture was last seen to change in. */
const BLOCK = 812;
/** The thirteen characters after the `#` in the name of an account whose name does not fit its number. */
const HASHED = "lahl5g6q6hxia";
/** A path of 256 characters: the longest there is. */
const LONGEST = `/${"a".repeat(255)}`;

describe.each(ROADS)("a picture's address, asked from %s", (_name, page, door) => {
    beforeEach(() => happy().setURL(`${page}/`));

    const ADDRESSES: [what: string, picture: string, pictureBlock: number | undefined, written: string][] = [
        ["the plain path", ALICE, undefined, ALICE],
        ["block 0: the plain path", ALICE, 0, ALICE],
        ["a block that is not 0", ALICE, BLOCK, `${ALICE}?v=${BLOCK}`],
        ["an account whose name does not fit its number: `#` and thirteen characters", `/avatar/#${HASHED}`, BLOCK, `/avatar/%23${HASHED}?v=${BLOCK}`],
        ["256 characters", LONGEST, undefined, LONGEST],
    ];
    it.each(ADDRESSES)("AN ADDRESS, AS IT WAS (%s): the site, and under it the path as an address writes it", (_what, picture, pictureBlock, written) => {
        expect(pictureAddress(picture, pictureBlock)).toBe(`${door}${written}`);
    });

    it("a part `..`, which a browser resolves away, would be asked at another place than it was written under: NO ADDRESS", () => {
        expect(pictureAddress("/../tokens/x", BLOCK)).toBeUndefined();
    });
});

describe("text that is no path of a picture", () => {
    beforeEach(() => happy().setURL(`${ROADS[0][1]}/`));

    it.each([
        ["two slashes at its start, which begin a host", "//host/x"],
        ["a backslash, which a browser reads as a slash", "/\\host/x"],
        ["backslashes and no slash", "\\\\host\\x"],
        ["an address with a scheme", "https://evil.example/x"],
        ["no slash at its start", ALICE.slice(1)],
        ["a control character", "/avatar/ali\u0000ce"],
        ["257 characters", `${LONGEST}a`],
        ["a part that cannot be written as an address: one half of a character pair, alone", "/avatar/\ud800"],
    ])("NO ADDRESS (%s)", (_what, picture) => {
        expect(pictureAddress(picture, BLOCK)).toBeUndefined();
    });
});
