import { describe, expect, it } from "vitest";

import { openSettings } from "../../../CommonApi/common/packages/common-lib/src/settings";
import { HOME_SETTINGS, type HomeSettings, cleanSettings, closed, opened, read } from "./desk";
import { frontAfter, listWith } from "./grid";
import { ownPage } from "./own-page";
import { SECTIONS, deskFor, settingsAddress, settingsAt, settingsCopy, settingsStoreFor, shownFor } from "./settings-core";
import { whatGoes } from "./what-goes";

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
    it("the person's own: the one place the dock has always kept them", () => {
        expect(settingsStoreFor("alice7", [])).toBe("home.settings.v1.alice7");
    });

    it("in a role: a place of that person in that role, never the person's own and never another person's", () => {
        const inRole = settingsStoreFor("alice7", ROLE);
        expect(inRole).toBe("home.settings.v1.alice7/roles/acme1");
        expect(inRole).not.toBe(settingsStoreFor("alice7", []));
        expect(inRole).not.toBe(settingsStoreFor("bob8", ROLE));
    });
});

/** What a device keeps, as `localStorage` does. */
const device = () => {
    const kept = new Map<string, string>();
    return { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, text: string) => void kept.set(key, text) };
};
/** The dock's settings of `person` as themselves, or in the role of `path`, as the dock opens them: over this device's copy alone. */
const settingsOf = (storage: ReturnType<typeof device>, person: string, path: typeof ROLE) =>
    openSettings<HomeSettings>({ account: person, app: "home", name: "preferences", defaults: HOME_SETTINGS, clean: cleanSettings, cache: settingsCopy(storage, person, path) });

describe("this device's copy of the settings of the account in use (settingsCopy)", () => {
    it("IT IS BOUND WHEN THE SETTINGS ARE OPENED: a role entered afterwards moves neither what is kept nor what is read", () => {
        const storage = device();
        const path = [...ROLE.slice(0, 0)];
        const copy = settingsCopy(storage, "alice1", path);
        // (The role is entered after the person's settings were opened: whoever holds the path sees the role now.)
        path.push(...ROLE);
        copy.write("the person's");
        storage.setItem(settingsStoreFor("alice1", ROLE), "the role's");
        expect([storage.getItem(settingsStoreFor("alice1", [])), copy.read()]).toEqual(["the person's", "the person's"]);
    });

    it("AN APP ADDED IN A ROLE is on that role's list on this device, and not on the person's own", () => {
        const storage = device();
        const inRole = settingsOf(storage, "alice1", ROLE);
        inRole.set({ apps: listWith(inRole.get().apps ?? [], "shop") });
        expect([settingsOf(storage, "alice1", ROLE).get().apps, settingsOf(storage, "alice1", []).get().apps]).toEqual([["shop"], undefined]);
    });

    it("A WRITE NEVER CROSSES: pressed as the person and kept after a role was entered, it is in the person's list; and the other way round", () => {
        const storage = device();
        const own = settingsOf(storage, "alice1", []);
        const inRole = settingsOf(storage, "alice1", ROLE);
        // (The person's press, kept when the role's settings were opened after theirs; then the role's own.)
        own.set({ apps: ["notes"] });
        inRole.set({ apps: ["shop"] });
        expect([settingsOf(storage, "alice1", []).get().apps, settingsOf(storage, "alice1", ROLE).get().apps]).toEqual([["notes"], ["shop"]]);
    });
});

describe("the desk in use (deskFor)", () => {
    it("ENTERING A ROLE CHANGES NOTHING OF WHAT THE PERSON HAS OPEN AS THEMSELVES: the role's list is held against the role's own desk, and the app that was in front is in front again, in its place, when the role is left", () => {
        const stored = read(null);
        const own = deskFor(stored, "alice1", []);
        opened(own, "shop", "/cart");
        opened(own, "notes", "/today");
        // (A role is entered whose list has no "shop", which was in front: the home screen, and "shop" is put down.)
        const roleHas = (app: string) => app === "notes";
        const role = deskFor(stored, "alice1", ROLE);
        const entered = frontAfter({ app: "shop", at: "/cart", listed: true }, { has: roleHas, left: undefined, place: (app) => role.routes[app] });
        // (What main.ts `dropGone` does with the desk in use: what `whatGoes` names goes from it. Everything else is known, and no reason.)
        const gone = whatGoes(
            { storeSaid: true, blocked: [], allowed: [], offer: undefined, refused: undefined, open: role.open, places: Object.keys(role.routes), loaded: [], front: undefined, onTop: [] },
            { inDock: roleHas, sessionAuth: { answer: undefined }, stack: { inUse: true, confirmed: true, auth: [] }, networksOwn: () => false },
        ).desk;
        for (const app of gone) closed(role, app);
        // (The role is left: the person's own desk and list are in use again.)
        const back = deskFor(stored, "alice1", []);
        const left = frontAfter(undefined, { has: (app) => app === "shop" || app === "notes", left: entered.put, place: (app) => back.routes[app] });
        expect({ inRole: [entered.front, role.open, gone], after: [back.open, back.routes, left.front] }).toEqual({
            inRole: [undefined, [], []],
            after: [["shop", "notes"], { shop: "/cart", notes: "/today" }, { app: "shop", at: "/cart" }],
        });
    });

    it("the desk of a person in a role is theirs in that role: not another person's in it, and not theirs in another role", () => {
        const stored = read(null);
        opened(deskFor(stored, "alice1", ROLE), "shop", "/cart");
        const OTHER = [{ account: "club2", level: "active" }] as unknown as typeof ROLE;
        expect([deskFor(stored, "alice1", ROLE).open, deskFor(stored, "bob22", ROLE).open, deskFor(stored, "alice1", OTHER).open]).toEqual([["shop"], [], []]);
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
