// THE APP IN FRONT ACROSS A CHANGE OF ROLE (role-front.ts; gofractally/psibase#2930).
//
// First the rule by what it is given. Then the rule as the dock plays it: a dock of the test's own around the keeper
// (the app in front, the frames that stand, where each app last was, the tab's history), in which the person and the
// dock do what main.ts does, in the order of the run that went wrong. The dock's page itself is not played here: it
// needs a browser, and a walk on a node plays it.
import { describe, expect, it } from "vitest";

import { address, parse } from "./desk";
import { type Noted, frontAfterRole, roleFront } from "./role-front";
import { settingsAddress, settingsAt } from "./settings-core";

/** The app that is in front when the role changes, and the place it is at; another app, and a place of it. */
const LEDGER = "ledger-app1";
const AT = "/books/7";
const NOTES = "notes-app2";
const PAGE = "/drafts";

const none = new Set<string>();

describe("what comes in front once the role is taken", () => {
    const note = { app: LEDGER, at: AT };
    it("the note stands and nothing was opened: the app noted is still the one in front, its frame went, and it comes back at the place noted", () => {
        expect(frontAfterRole({ note, active: LEDGER, frames: none, opened: false })).toEqual({ app: LEDGER, at: AT });
    });
    it("the dock itself took the app from the front (the notice of a role that was left) and nothing was opened: it comes back at the place noted", () => {
        expect(frontAfterRole({ note, active: undefined, frames: none, opened: false })).toEqual({ app: LEDGER, at: AT });
    });
    it("the dock's own page opened since (Settings, the home screen): no app is in front, and the app noted does not come back", () => {
        expect(frontAfterRole({ note, active: undefined, frames: none, opened: true })).toBeUndefined();
    });
    it("another app opened since: that app stays as it is", () => {
        expect(frontAfterRole({ note, active: NOTES, frames: new Set([NOTES]), opened: true })).toBeUndefined();
    });
    it("another app opened since, and its frame went too (a rung was found gone after): that app is loaded afresh where it last was, not the app noted", () => {
        expect(frontAfterRole({ note, active: NOTES, frames: none, opened: true })).toEqual({ app: NOTES, at: undefined });
    });
    it("another app is in front without a frame though the person opened nothing: it is the app in front that is loaded, not the app noted", () => {
        expect(frontAfterRole({ note, active: NOTES, frames: none, opened: false })).toEqual({ app: NOTES, at: undefined });
    });
    it("the same app opened again by the person since: it stays as they opened it, not loaded a second time and not moved to the place noted", () => {
        expect(frontAfterRole({ note, active: LEDGER, frames: new Set([LEDGER]), opened: true })).toBeUndefined();
    });
    it("the person opened something that is not in front yet, and the app noted still is, without a frame: it is loaded afresh where it last was", () => {
        expect(frontAfterRole({ note, active: LEDGER, frames: none, opened: true })).toEqual({ app: LEDGER, at: undefined });
    });
});

describe("what a note holds, and what it asks once the role is taken", () => {
    it("the app in front when it was taken, at the place the desk has of it", () => {
        const fronts = roleFront({ active: () => LEDGER, at: (app) => (app === LEDGER ? AT : PAGE), frames: none });
        expect(fronts.note().back()).toEqual({ app: LEDGER, at: AT });
    });
    it("which frames stand is asked once the role is taken: the app in front has its frame again by then, and nothing comes", () => {
        const frames = new Set<string>();
        const noted = roleFront({ active: () => LEDGER, at: () => AT, frames }).note();
        frames.add(LEDGER);
        expect(noted.back()).toBeUndefined();
    });
});

/**
 * A DOCK AROUND THE KEEPER, as main.ts is: the app in front, the frames that stand, where each app last was, and the
 * tab's history. `person`: what a person does, as main.ts does it (each tells the keeper, as there). `role`: what the
 * dock does at a change of role. `loaded`: every page the dock loaded, in order, by its address.
 */
const dock = () => {
    let active: string | undefined;
    const frames = new Set<string>();
    const routes: Record<string, string> = {};
    let entries = ["/"];
    let entry = 0;
    const loaded: string[] = [];
    const fronts = roleFront({ active: () => active, at: (app) => routes[app], frames });
    const here = () => entries[entry];
    const asked = () => {
        const [pathname, hash] = here().split("#");
        return { pathname, hash: hash === undefined ? "" : `#${hash}` };
    };
    const push = (to: string) => {
        entries = [...entries.slice(0, entry + 1), to];
        entry += 1;
    };
    /**
     * main.ts `show`: the app is in front, its frame is made where it has none, and its page says its place, which
     * the entry of the tab's history then names. `pushed`: a new entry (counted as the person's opening, as there).
     */
    const show = (app: string, path: string | undefined, pushed: boolean) => {
        if (pushed) fronts.opened();
        active = app;
        routes[app] = path ?? routes[app] ?? "/";
        const to = address(app, routes[app]);
        if (pushed && to !== here()) push(to);
        if (!frames.has(app)) {
            frames.add(app);
            loaded.push(to);
        }
        entries[entry] = to;
    };
    /** main.ts `unloadAll`. */
    const unload = () => frames.clear();
    /** The notice of a role that was left, while it is up: the note of what comes up on OK (main.ts `roleLeft`). */
    let notice: { front?: Noted } | undefined;
    return {
        loaded,
        address: here,
        /** What the stage shows: the app in front; else Settings where the dock's address says so; else the home screen. */
        front: () => active ?? (settingsAt(asked().pathname, asked().hash) ? "Settings" : "the home screen"),
        person: {
            /** A row or a tile of the dock's that opens an app. */
            opens: (app: string, path?: string) => (notice ? void (fronts.opened(), (notice = { front: fronts.note({ app, at: path }) })) : show(app, path, true)),
            /** "Settings", in the account's menu (main.ts `openSettingsPage`, whose `showDesktop` tells the keeper). */
            settings: () => {
                fronts.opened();
                if (!settingsAt(asked().pathname, asked().hash)) push(settingsAddress());
                active = undefined;
            },
            /** "Home", in the network's menu (main.ts `goHome`, whose `showDesktop` tells the keeper). */
            home: () => {
                fronts.opened();
                active = undefined;
                if (here() !== "/") push("/");
            },
            /** The browser's Back (main.ts, `popstate`). */
            back: () => {
                fronts.opened();
                entry -= 1;
                const place = parse(asked().pathname, "", asked().hash);
                if (!place) return void (active = undefined);
                if (notice) return void (notice = { front: fronts.note({ app: place.app, at: place.path }) });
                if (frames.has(place.app)) return void (active = place.app);
                show(place.app, place.path, false);
            },
            /** OK, on the notice of a role that was left (main.ts `leftRoleSeen`). */
            ok: () => {
                const back = notice?.front?.back();
                notice = undefined;
                if (back) show(back.app, back.at, false);
            },
        },
        role: {
            /**
             * A ROLE IS ENTERED OR LEFT BY THE PERSON (main.ts `roleChanged`): noted, every frame taken down. What is
             * handed back is what happens later, when the supervisor's frame has answered: `taken`, it took the role;
             * `refused`, it did not, and the role is left with the notice (main.ts `leftRole`).
             */
            changes: () => {
                const front = fronts.note();
                unload();
                return {
                    taken: () => {
                        const back = front.back();
                        if (back) show(back.app, back.at, false);
                    },
                    refused: () => {
                        notice = active ? { front: fronts.note() } : {};
                        unload();
                        active = undefined;
                        notice = notice.front ? notice : { front };
                    },
                };
            },
            /**
             * THE STACK IS CONFIRMED AGAIN (main.ts `confirmNow`): noted when it is asked. What is handed back is the
             * answer that a rung is gone: every frame is taken down then, and no app is in front until one is shown.
             */
            reconfirms: () => {
                const front = fronts.note();
                return {
                    rungGone: () => {
                        unload();
                        const back = front.back();
                        active = undefined;
                        if (back) show(back.app, back.at, false);
                    },
                };
            },
        },
    };
};
/** A dock with the ledger in front at its place, opened by the person, and nothing else. */
const withLedger = () => {
    const d = dock();
    d.person.opens(LEDGER, AT);
    d.loaded.length = 0;
    return d;
};
const what = (d: ReturnType<typeof dock>) => ({ front: d.front(), address: d.address(), loaded: [...d.loaded] });

describe("a role is entered or left by the person, and the app that was in front", () => {
    it("nothing opened since: it comes back, loaded afresh at its place", () => {
        const d = withLedger();
        d.role.changes().taken();
        expect(what(d)).toEqual({ front: LEDGER, address: address(LEDGER, AT), loaded: [address(LEDGER, AT)] });
    });
    it("THE RUN THAT WENT WRONG: Settings is opened before the role is taken, and the role is taken after: Settings stays in front, the address stays Settings', and nothing is loaded", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.settings();
        role.taken();
        expect(what(d)).toEqual({ front: "Settings", address: settingsAddress(), loaded: [] });
    });
    it("the home screen is opened before the role is taken: the home screen stays", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.home();
        role.taken();
        expect(what(d)).toEqual({ front: "the home screen", address: "/", loaded: [] });
    });
    it("a step Back to the dock's own page before the role is taken: it stays", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.back();
        role.taken();
        expect(what(d)).toEqual({ front: "the home screen", address: "/", loaded: [] });
    });
    it("another app is opened before the role is taken: that app stays, and the one noted is not loaded", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.opens(NOTES, PAGE);
        role.taken();
        expect(what(d)).toEqual({ front: NOTES, address: address(NOTES, PAGE), loaded: [address(NOTES, PAGE)] });
    });
    it("a second change before the first is taken, Settings opened between: neither brings the app back", () => {
        const d = withLedger();
        const first = d.role.changes();
        d.person.settings();
        const second = d.role.changes();
        first.taken();
        second.taken();
        expect(what(d)).toEqual({ front: "Settings", address: settingsAddress(), loaded: [] });
    });
});

describe("the role is left without the person asking (the notice, and its OK), and the app that was in front", () => {
    it("nothing opened since: the dock takes the app from the front for the notice, and on OK it comes back at its place", () => {
        const d = withLedger();
        d.role.changes().refused();
        d.person.ok();
        expect(what(d)).toEqual({ front: LEDGER, address: address(LEDGER, AT), loaded: [address(LEDGER, AT)] });
    });
    it("Settings opened before the role was found left: on OK Settings stays, and nothing is loaded", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.settings();
        role.refused();
        d.person.ok();
        expect(what(d)).toEqual({ front: "Settings", address: settingsAddress(), loaded: [] });
    });
    it("the home screen opened before the role was found left: on OK the home screen stays", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.home();
        role.refused();
        d.person.ok();
        expect(what(d)).toEqual({ front: "the home screen", address: "/", loaded: [] });
    });
    it("a step Back to the dock's own page while the notice is up: on OK the app does not come back over it", () => {
        const d = withLedger();
        d.role.changes().refused();
        d.person.back();
        d.person.ok();
        expect(what(d)).toEqual({ front: "the home screen", address: "/", loaded: [] });
    });
    it("another app opened before the role was found left: on OK it is that app that comes up, where it was", () => {
        const d = withLedger();
        const role = d.role.changes();
        d.person.opens(NOTES, PAGE);
        d.loaded.length = 0;
        role.refused();
        d.person.ok();
        expect(what(d)).toEqual({ front: NOTES, address: address(NOTES, PAGE), loaded: [address(NOTES, PAGE)] });
    });
    it("another app asked for while the notice is up: on OK it is that app that comes up", () => {
        const d = withLedger();
        d.role.changes().refused();
        d.person.opens(NOTES, PAGE);
        d.person.ok();
        expect({ front: d.front(), loaded: [...d.loaded] }).toEqual({ front: NOTES, loaded: [address(NOTES, PAGE)] });
    });
});

describe("a rung of the stack is found gone when it is confirmed again, and the app that was in front", () => {
    it("nothing opened since: it comes back, loaded afresh at its place", () => {
        const d = withLedger();
        d.role.reconfirms().rungGone();
        expect(what(d)).toEqual({ front: LEDGER, address: address(LEDGER, AT), loaded: [address(LEDGER, AT)] });
    });
    it("Settings opened while it was being confirmed: Settings stays, and nothing is loaded", () => {
        const d = withLedger();
        const asked = d.role.reconfirms();
        d.person.settings();
        asked.rungGone();
        expect(what(d)).toEqual({ front: "Settings", address: settingsAddress(), loaded: [] });
    });
    it("the home screen opened while it was being confirmed: the home screen stays", () => {
        const d = withLedger();
        const asked = d.role.reconfirms();
        d.person.home();
        asked.rungGone();
        expect(what(d)).toEqual({ front: "the home screen", address: "/", loaded: [] });
    });
    it("another app opened while it was being confirmed: its frame goes with the others, and it is that app that is loaded afresh", () => {
        const d = withLedger();
        const asked = d.role.reconfirms();
        d.person.opens(NOTES, PAGE);
        d.loaded.length = 0;
        asked.rungGone();
        expect(what(d)).toEqual({ front: NOTES, address: address(NOTES, PAGE), loaded: [address(NOTES, PAGE)] });
    });
});
