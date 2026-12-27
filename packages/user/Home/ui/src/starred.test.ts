// THE STARS OF BEFORE (starred.ts): what they still do (the order of a home screen that was never arranged), and that
// nothing writes them.
import { describe, expect, it } from "vitest";

import { seeded, withoutStars } from "./starred";

const app = (name: string) => ({ app: name, name: name.toUpperCase() });
const MAIL = app("mail-box1");
const FORUM = app("forum-hub2");
const WALLET = app("wallet-app3");
const VIDEOS = app("videos-app4");
const FILES = app("files-app5");
/** The person's apps, in the dock's order. */
const APPS = [MAIL, FORUM, WALLET, VIDEOS, FILES];
const names = (apps: readonly { app: string }[]) => apps.map((one) => one.app);
const ARRANGED = { pages: [[FILES.app, MAIL.app]] };

describe("a home screen that was never arranged", () => {
    it("starts with the apps the person had starred, IN THEIR STARRED ORDER, then the rest in the order they had", () => {
        expect(names(seeded(APPS, { favourites: [VIDEOS.app, MAIL.app, WALLET.app] }))).toEqual(names([VIDEOS, MAIL, WALLET, FORUM, FILES]));
    });
    it("the apps come back as they were handed in: the same records, none lost, none twice", () => {
        const order = seeded(APPS, { favourites: [FILES.app, FORUM.app] });
        expect(order).toEqual([FILES, FORUM, MAIL, WALLET, VIDEOS]);
        expect(order.every((one) => APPS.includes(one))).toBe(true);
    });
    it("a star for an app the person no longer has is left out", () => {
        expect(names(seeded(APPS, { favourites: ["gone-app9", WALLET.app] }))).toEqual(names([WALLET, MAIL, FORUM, VIDEOS, FILES]));
    });
    it("an app starred twice stands once, where it was starred first", () => {
        expect(names(seeded(APPS, { favourites: [WALLET.app, FILES.app, WALLET.app] }))).toEqual(names([WALLET, FILES, MAIL, FORUM, VIDEOS]));
    });
    it("no stars at all (the list was never edited), or no settings yet: the apps as they are", () => {
        expect(seeded(APPS, {})).toEqual(APPS);
        expect(seeded(APPS, undefined)).toEqual(APPS);
    });
    it("every star taken away: the apps as they are", () => {
        expect(seeded(APPS, { favourites: [] })).toEqual(APPS);
    });
    it("what it was handed is not changed", () => {
        const given = [MAIL, FORUM, WALLET, VIDEOS, FILES];
        const stars = [FILES.app, WALLET.app];
        seeded(given, { favourites: stars });
        expect(names(given)).toEqual([MAIL.app, FORUM.app, WALLET.app, VIDEOS.app, FILES.app]);
        expect(stars).toEqual([FILES.app, WALLET.app]);
    });
});

describe("a home screen the person arranged", () => {
    it("THE STARS ARE NOT READ: the apps are handed on in the dock's order", () => {
        expect(names(seeded(APPS, { launcher: ARRANGED, favourites: [VIDEOS.app, MAIL.app] }))).toEqual(names(APPS));
    });
    it("arranged with nothing on it is arranged", () => {
        expect(names(seeded(APPS, { launcher: { pages: [[]] }, favourites: [VIDEOS.app] }))).toEqual(names(APPS));
    });
});

describe("a write of the settings", () => {
    it("NEVER CARRIES THE STARS, whoever handed them in: the key is not there at all", () => {
        const carried = withoutStars({ appearance: "dark", favourites: [MAIL.app], launcher: ARRANGED });
        expect(carried).toEqual({ appearance: "dark", launcher: ARRANGED });
        expect("favourites" in carried).toBe(false);
    });
    it("stars handed in as nothing are not carried either (a key with no value would take the kept ones away)", () => {
        expect("favourites" in withoutStars({ favourites: undefined, appearance: "light" })).toBe(false);
    });
    it("everything else is carried as it was, and what was handed in is not changed", () => {
        const given = { appearance: "auto", reach: { [MAIL.app]: true }, favourites: [FORUM.app] };
        expect(withoutStars(given)).toEqual({ appearance: "auto", reach: { [MAIL.app]: true } });
        expect(given.favourites).toEqual([FORUM.app]);
        expect(withoutStars({ appearance: "dark" })).toEqual({ appearance: "dark" });
    });
});
