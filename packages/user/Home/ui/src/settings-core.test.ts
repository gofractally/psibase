import { describe, expect, it } from "vitest";

import { ownPage } from "./own-page";
import { SECTIONS, settingsAddress, settingsAt, settingsStoreFor, shownFor } from "./settings-core";

const ROLE = [{ account: "acme1", level: "active" }] as unknown as Parameters<typeof settingsStoreFor>[1];

describe("which address of the dock asks for Settings", () => {
    it("the dock's own page with `#settings`, bare or with one word", () => {
        expect(settingsAt("/", "#settings")).toEqual({ word: "" });
        expect(settingsAt("/", "#settings/")).toEqual({ word: "" });
        expect(settingsAt("/", "#settings/apps")).toEqual({ word: "apps" });
        expect(settingsAt("/", "#settings/apps/")).toEqual({ word: "apps" });
        expect(settingsAt("/", "#settings/nothing-of-that-name")).toEqual({ word: "nothing-of-that-name" });
    });

    it("no other: an app's address, another fragment, a word that only begins alike, a deeper path", () => {
        expect(settingsAt("/@forum/", "#settings")).toBeUndefined();
        expect(settingsAt("/ways.html", "#settings")).toBeUndefined();
        expect(settingsAt("/", "")).toBeUndefined();
        expect(settingsAt("/", "#")).toBeUndefined();
        expect(settingsAt("/", "#settingsx")).toBeUndefined();
        expect(settingsAt("/", "#activity")).toBeUndefined();
        expect(settingsAt("/", "#settings/apps/more")).toBeUndefined();
        expect(settingsAt("/", "#settings/apps?x=1")).toBeUndefined();
    });

    it("the addresses the frame goes to are ones it opens at", () => {
        expect(settingsAddress()).toBe("/#settings");
        for (const s of SECTIONS) {
            const to = new URL(settingsAddress(s.id), "https://home.example");
            expect(settingsAt(to.pathname, to.hash)).toEqual({ word: s.id });
        }
    });
});

describe("what the frame shows for an address", () => {
    it("a section the address names, wide: that section beside the list, no way back needed", () => {
        expect(shownFor({ word: "apps" }, false, false)).toEqual({ section: "apps", list: true, back: false });
        expect(shownFor({ word: "keys" }, false, false)).toEqual({ section: "keys", list: true, back: false });
    });

    it("narrow: the section alone, with the way back to the list", () => {
        expect(shownFor({ word: "apps" }, true, false)).toEqual({ section: "apps", list: false, back: true });
    });

    it("the bare address: the first section beside the list (wide); the list alone (narrow)", () => {
        expect(shownFor({ word: "" }, false, false)).toEqual({ section: "general", list: true, back: false });
        expect(shownFor({ word: "" }, true, false)).toEqual({ section: undefined, list: true, back: false });
    });

    it("a word that names no section is General, at either width", () => {
        expect(shownFor({ word: "limits" }, false, false).section).toBe("general");
        expect(shownFor({ word: "role" }, false, false).section).toBe("general");
        expect(shownFor({ word: "zzz" }, true, false)).toEqual({ section: "general", list: false, back: true });
    });

    it("IN A ROLE: the role's own page, whatever the address names, and no list of the person's sections", () => {
        for (const word of ["", "general", "apps", "keys", "zzz"])
            for (const narrow of [false, true]) expect(shownFor({ word }, narrow, true)).toEqual({ section: "role", list: false, back: false });
    });
});

describe("where the settings the frame shows are kept on this device", () => {
    it("the person's own: the one place the dock keeps the device's copy of their record", () => {
        expect(settingsStoreFor("alice7", [])).toBe("home.settings.v2.alice7");
    });

    it("in a role: a place of that person in that role, never the person's own and never another person's", () => {
        const inRole = settingsStoreFor("alice7", ROLE);
        expect(inRole).toBe("home.settings.v2.alice7/roles/acme1");
        expect(inRole).not.toBe(settingsStoreFor("alice7", []));
        expect(inRole).not.toBe(settingsStoreFor("bob8", ROLE));
    });
});

describe("a page of the dock's own on the stage", () => {
    it("is up from when it is put until it is taken down, and the section is shown only then", () => {
        const section = { hidden: true };
        const log: string[] = [];
        const page = ownPage(() => section);
        page.show();
        expect([page.up, section.hidden]).toEqual([false, true]);
        page.put((root) => (log.push(root === section ? "mounted" : "elsewhere"), () => log.push("down")));
        page.show();
        expect([page.up, section.hidden]).toEqual([true, false]);
        page.take();
        page.show();
        expect([page.up, section.hidden]).toEqual([false, true]);
        expect(log).toEqual(["mounted", "down"]);
    });

    it("put again, the one that was up is taken down first; taken down twice, it is done once", () => {
        const log: string[] = [];
        const page = ownPage(() => ({ hidden: true }));
        page.put(() => () => log.push("first down"));
        page.put(() => (log.push("second up"), () => log.push("second down")));
        expect(log).toEqual(["first down", "second up"]);
        page.take();
        page.take();
        expect(log).toEqual(["first down", "second up", "second down"]);
    });
});
