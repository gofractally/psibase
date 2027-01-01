// THE SIGNED-IN PERSON'S OWN PICTURE AND DISPLAY NAME, AS THE DOCK DRAWS THEM (own-picture.ts): read from what it
// hands back, with an `el` that makes plain records in place of elements (as account-ways.test.ts reads the account's
// panel). A record of an image keeps the address it was given and who listens for its failure; `fails` is the
// browser's word that the picture did not load.
import { describe, expect, it } from "vitest";

import type { Live, Profile } from "./hooks";
import { hooksDummy } from "./hooks-dummy";
import { ownPicture, ownProfile } from "./own-picture";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[]; src?: string; hears: (() => void)[]; now?: Made; addEventListener(type: string, hear: () => void): void; replaceWith(node: Made): void };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => {
    const made: Made = { tag, attrs, kids, hears: [], addEventListener: (type, hear) => void (type === "error" && made.hears.push(hear)), replaceWith: (node) => void (made.now = node) };
    return made;
}) as unknown as Parameters<typeof ownPicture>[0];
/** What stands where `node` was put: the picture asked for (its address) or the letter, with its class. */
const seen = (node: Node): { img: string | undefined; class: string } | { letter: string; class: string } => {
    const made = node as unknown as Made;
    if (made.now) return seen(made.now as unknown as Node);
    return made.tag === "img" ? { img: made.src, class: made.attrs.class } : { letter: made.kids.join(""), class: made.attrs.class };
};
/** The picture at `node` did not load. */
const fails = (node: Node) => (node as unknown as Made).hears.forEach((hear) => hear());
/** A drawing as a person reads it: each element as its tag (with its id or class) and what is in it. */
const read = (node: Node | string): unknown => {
    if (typeof node === "string") return node;
    const made = node as unknown as Made;
    return [`${made.tag}${made.attrs.id ? `#${made.attrs.id}` : made.attrs.class ? `.${made.attrs.class}` : ""}`, ...made.kids.map((kid) => read(kid as unknown as Node | string))];
};

/** The dock's page, and the dock's own letter for an account (main.ts `mark`), as the test stands for them. */
const HERE = "https://home.network.test";
const letter = (cls: string) => () => el("span", { class: cls }, "A");
const LETTER = (cls = "avatar") => ({ letter: "A", class: cls });
/** `@name` as the dock says it (main.ts `acct`). */
const named = (who: string) => el("span", { class: "acct" }, `@${who}`);
const ACCT = (who: string) => ["span.acct", `@${who}`];
const LINE = ["small", "Signed in, for every app here"];

const answered = (data: Profile | null): Live<Profile | null> => ({ pending: false, followed: true, data });
const GONE: Live<Profile | null> = { pending: false, followed: false };
const FAILED: Live<Profile | null> = { pending: false, followed: false, error: { reason: "the plugin could not be asked", retry: () => undefined } };
const shows = (more: Partial<Profile>): Profile => ({ displayName: "", picture: "", pictureBlock: 0, ...more });

/** The dock's holder for `who`, what its bar's button shows (`mark`) and its panel's head (`head`). */
const dock = (who = "alice1") => {
    const mine = ownPicture(el, HERE);
    return {
        mine,
        says: (now: Live<Profile | null>) => mine.heard(who, now),
        mark: (cls = "avatar") => mine.mark(who, cls, letter(cls)),
        head: () => read(mine.head(who, mine.mark(who, "avatar big", letter("avatar big")), named(who))),
    };
};
/** The mark drawn for a profile that names `picture` at `pictureBlock`. */
const drawn = (picture: string, pictureBlock = 0, who = "alice1") => {
    const { says, mark } = dock(who);
    says(answered(shows({ picture, pictureBlock })));
    return seen(mark());
};

describe("the signed-in person's picture, in place of the letter (own-picture mark)", () => {
    it("A PICTURE ANSWERED is drawn in the letter's own class: asked at the dock's own door to Profiles, at the answered path, with the block it changed in", () => {
        expect(drawn("/avatar/alice1", 7)).toEqual({ img: "/proxy/profiles/avatar/alice1?v=7", class: "avatar icon" });
    });
    it("a picture that has not been seen to change (block 0) is asked at the path alone; drawn big, it has the big letter's class", () => {
        const { says, mark } = dock();
        says(answered(shows({ picture: "/avatar/alice1" })));
        expect(seen(mark("avatar big"))).toEqual({ img: "/proxy/profiles/avatar/alice1", class: "avatar big icon" });
    });
    it("THE PICTURE IS THE SIGNED-IN ACCOUNT'S OWN: what is held of one account is drawn for no other, neither its picture nor its name", () => {
        const { mine, says } = dock("alice1");
        says(answered(shows({ displayName: "Alice", picture: "/avatar/alice1", pictureBlock: 7 })));
        const mark = mine.mark("bob22", "avatar", letter("avatar"));
        expect([seen(mark), read(mine.head("bob22", mark, named("bob22")))]).toEqual([LETTER(), ["div#me-who", ["span.avatar", "A"], ["div", ["b", ACCT("bob22")], LINE]]]);
    });

    it("NOTHING ANSWERED YET: the letter, as it was", () => {
        expect(seen(dock().mark())).toEqual(LETTER());
    });
    it.each([
        ["the profile names no picture", answered(shows({ displayName: "Alice" }))],
        ["the account has made no profile", answered(null)],
        ["the profile could not be read", FAILED],
        ["what was handed holds no longer", GONE],
    ])("%s, after a picture was drawn: the letter again, and no image with no address", (_name, now) => {
        const { says, mark } = dock();
        says(answered(shows({ picture: "/avatar/alice1", pictureBlock: 7 })));
        says(now);
        expect(seen(mark())).toEqual(LETTER());
    });

    it("THE PICTURE DOES NOT LOAD: the letter stands in where it was drawn, and that address is not drawn again; the next block's is, and so is the first one's once the answer has changed and come back", () => {
        const { says, mark } = dock();
        const first = shows({ picture: "/avatar/alice1", pictureBlock: 7 });
        says(answered(first));
        const [bar, panel] = [mark(), mark("avatar big")];
        fails(bar);
        fails(panel);
        expect([seen(bar), seen(panel)]).toEqual([LETTER(), LETTER("avatar big")]);
        // (Drawn again, as the bar is at every change of anything: the letter, and nothing asked for.)
        expect(seen(mark())).toEqual(LETTER());
        says(answered({ ...first, pictureBlock: 8 }));
        expect(seen(mark())).toEqual({ img: "/proxy/profiles/avatar/alice1?v=8", class: "avatar icon" });
        says(answered(first));
        expect(seen(mark())).toEqual({ img: "/proxy/profiles/avatar/alice1?v=7", class: "avatar icon" });
    });
    it("a picture that fails only after the answer named another: the other one is drawn still", () => {
        const { says, mark } = dock();
        says(answered(shows({ picture: "/avatar/alice1", pictureBlock: 7 })));
        const before = mark();
        says(answered(shows({ picture: "/avatar/alice1", pictureBlock: 8 })));
        fails(before);
        expect(seen(mark())).toEqual({ img: "/proxy/profiles/avatar/alice1?v=8", class: "avatar icon" });
    });
});

describe("the picture's address: what a plugin hands is bounded where it is drawn (own-picture pictureAddress, by shared-ui lib/picture-path.ts)", () => {
    it("AN ACCOUNT WHOSE NAME DOES NOT FIT ITS NUMBER: its picture's path ends in `#` and thirteen characters, and the `#` is written `%23`, so that the address does not end before it", () => {
        expect(drawn("/avatar/#lahl5g6q6hxia", 7, "tkbznonku")).toEqual({ img: "/proxy/profiles/avatar/%23lahl5g6q6hxia?v=7", class: "avatar icon" });
    });
    it("a `?`, a `%` and a space in a part are written encoded: nothing a plugin hands becomes a query or a second encoding", () => {
        expect(drawn("/avatar/a?v=9&b%41 c")).toEqual({ img: "/proxy/profiles/avatar/a%3Fv%3D9%26b%2541%20c", class: "avatar icon" });
    });
    it("a path of 256 characters is one", () => {
        const path = `/${"a".repeat(255)}`;
        expect(drawn(path)).toEqual({ img: `/proxy/profiles${path}`, class: "avatar icon" });
    });
    it.each([
        ["two slashes at its start, which begin a host", "//host/x"],
        ["a backslash, which a browser reads as a slash", "/\\host/x"],
        ["backslashes and no slash", "\\\\host\\x"],
        ["an address with a scheme", "https://evil.example/x"],
        ["no slash at its start", "avatar/alice1"],
        ["a control character", "/avatar/ali\u0000ce"],
        ["257 characters", `/${"a".repeat(256)}`],
        ["a part `..`, which would leave Profiles' door for another app's", "/../tokens/x"],
        ["a part that cannot be written as an address", "/avatar/\ud800"],
    ])("NO PATH OF PROFILES' SITE (%s): the letter", (_name, path) => {
        expect(drawn(path, 7)).toEqual(LETTER());
    });
    it("A DOCK'S PAGE THAT HAS NO ORIGIN an address can be written under (a browser says `null` for it): the letter, and nothing is thrown", () => {
        const mine = ownPicture(el, "null");
        mine.heard("alice1", answered(shows({ picture: "/avatar/alice1", pictureBlock: 7 })));
        expect(seen(mine.mark("alice1", "avatar", letter("avatar")))).toEqual(LETTER());
    });
});

describe("the head of the account's panel: who is signed in (own-picture head)", () => {
    it("WITH A DISPLAY NAME: the name as the bold line, `@name` a line of its own under it, and the line that was there under that", () => {
        const { says, head } = dock();
        says(answered(shows({ displayName: "Alice" })));
        expect(head()).toEqual(["div#me-who", ["span.avatar big", "A"], ["div", ["b", "Alice"], ["div", ACCT("alice1")], LINE]]);
    });
    it.each([
        ["none given", ""],
        ["only spaces", "   "],
        ["the account's name itself", "alice1"],
    ])("A DISPLAY NAME THAT IS NOT ONE (%s): exactly the two lines that were there, `@name` the bold one", (_name, displayName) => {
        const { says, head } = dock();
        says(answered(shows({ displayName })));
        expect(head()).toEqual(["div#me-who", ["span.avatar big", "A"], ["div", ["b", ACCT("alice1")], LINE]]);
    });
    it("a display name is drawn at most 64 characters long, by whole characters", () => {
        const { says, head } = dock();
        says(answered(shows({ displayName: `${"a".repeat(63)}\u{10348}${"b".repeat(10)}` })));
        expect(head()).toEqual(["div#me-who", ["span.avatar big", "A"], ["div", ["b", `${"a".repeat(63)}\u{10348}`], ["div", ACCT("alice1")], LINE]]);
    });
});

describe("the answer changes, the bar follows: each thing the watch hands is drawn, and says whether anything changed", () => {
    it("ANOTHER BLOCK, THE PICTURE GONE, ANOTHER NAME: each is what is drawn next, and is said to change the drawing; the same answer again is said to change nothing", () => {
        const dummy = hooksDummy();
        const { mine, mark, head } = dock("alice1");
        const changed: boolean[] = [];
        const stop = ownProfile(dummy.hooks, "alice1")?.((now) => void changed.push(mine.heard("alice1", now)));
        const bold = () => (head() as [string, unknown, [string, [string, unknown]]])[2][1][1];
        const shown: unknown[] = [[seen(mark()), bold()]];
        for (const next of [{ picture: "/avatar/alice1", pictureBlock: 7 }, { picture: "/avatar/alice1", pictureBlock: 7 }, { picture: "/avatar/alice1", pictureBlock: 8 }, { picture: "", pictureBlock: 8 }, { displayName: "Alice L" }]) {
            dummy.data.profiles.alice1 = { ...dummy.data.profiles.alice1, ...next };
            dummy.said("profile");
            shown.push([seen(mark()), bold()]);
        }
        stop?.();
        expect(shown).toEqual([
            [LETTER(), "Alice"],
            [{ img: "/proxy/profiles/avatar/alice1?v=7", class: "avatar icon" }, "Alice"],
            [{ img: "/proxy/profiles/avatar/alice1?v=7", class: "avatar icon" }, "Alice"],
            [{ img: "/proxy/profiles/avatar/alice1?v=8", class: "avatar icon" }, "Alice"],
            [LETTER(), "Alice"],
            [LETTER(), "Alice L"],
        ]);
        expect(changed).toEqual([true, true, false, true, true, true]);
    });
    it("the same answer, heard for another account, is said to change the drawing: it is that account's now", () => {
        const mine = ownPicture(el, HERE);
        const same = answered(shows({ displayName: "Sam" }));
        expect([mine.heard("alice1", same), mine.heard("alice1", same), mine.heard("bob22", same)]).toEqual([true, false, true]);
    });
    it("ANOTHER ACCOUNT, OR NOBODY (`forget`): nothing of the one before is drawn", () => {
        const { mine, says, mark, head } = dock();
        says(answered(shows({ displayName: "Alice", picture: "/avatar/alice1", pictureBlock: 7 })));
        mine.forget();
        expect([seen(mark()), head()]).toEqual([LETTER(), ["div#me-who", ["span.avatar big", "A"], ["div", ["b", ACCT("alice1")], LINE]]]);
    });
});
