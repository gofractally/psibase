// ARRIVING WITH A LINK that has a private part (`home.<network>/@forum/c/x#<an invitation's secret>`): the private
// part is in no address that is sent, it is not printed, and the person ends where the link led.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { MAX_HIDDEN_PART, MAX_SHOWN_PATH, carriedWords, keptPlace, partsOf } from "./arrive";
import { arrivalWelcome, nextAsked, nextKept, read, welcomeEnds, welcomeLater } from "./desk";
import { FRAGMENT_KEY, FRAGMENT_MS, MAX_FRAGMENT, forgetFragment, fragmentNow, keptPlaceOf, placeForRound, takeFragment, withoutFragment } from "./kept-fragment";

const SECRET = "#invite=Zm9ydW0tc2VjcmV0LWtleS0wMTIzNDU2Nzg5";
const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");

/** A storage that counts what is in it. */
const keeper = () => {
    const kept = new Map<string, string>();
    return { kept, getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) };
};

describe("the place the dock gives to a page it sends the tab to", () => {
    it("HAS NO FRAGMENT, and the fragment is kept in the tab for that exact place", () => {
        const tab = keeper();
        expect(placeForRound(tab, `/@forum/c/dev?from=mail${SECRET}`, 1000)).toBe("/@forum/c/dev?from=mail");
        expect(JSON.parse(tab.kept.get(FRAGMENT_KEY)!)).toEqual({ place: "/@forum/c/dev?from=mail", fragment: SECRET, at: 1000 });
        expect(tab.kept.size).toBe(1);
    });
    it("a place with no fragment, or a bare #, is kept as the place alone, in the room of what was kept before", () => {
        const tab = keeper();
        placeForRound(tab, `/@forum/c/dev${SECRET}`, 1000);
        expect(placeForRound(tab, "/@tokens/#", 2000)).toBe("/@tokens/");
        expect(JSON.parse(tab.kept.get(FRAGMENT_KEY)!)).toEqual({ place: "/@tokens/", fragment: "", at: 2000 });
        expect(takeFragment(tab, "/@forum/c/dev", 3000)).toBe("");
        expect(keptPlaceOf(tab, 3000)).toBe("/@tokens/");
        expect(takeFragment(tab, "/@tokens/", 3000)).toBe("");
        expect(tab.kept.size).toBe(0);
    });
    it("the place the tab was sent away from is read WITHOUT being taken, for ten minutes; its fragment is still taken at that place alone", () => {
        const tab = keeper();
        placeForRound(tab, `/@forum/c/dev${SECRET}`, 1000);
        expect(keptPlaceOf(tab, 2000)).toBe("/@forum/c/dev");
        expect(keptPlaceOf(tab, 2000)).toBe("/@forum/c/dev");
        expect(takeFragment(tab, "/@forum/c/dev", 2000)).toBe(SECRET);
        expect(keptPlaceOf(tab, 2000)).toBeUndefined();
        placeForRound(tab, `/@forum/c/dev${SECRET}`, 1000);
        expect(keptPlaceOf(tab, 1001 + FRAGMENT_MS)).toBeUndefined();
        expect(tab.kept.size).toBe(0);
        expect(keptPlaceOf(undefined, 1)).toBeUndefined();
    });
    it("ONE record at most: a second place with a fragment takes the first one's room", () => {
        const tab = keeper();
        placeForRound(tab, "/@a/#one", 1000);
        placeForRound(tab, "/@b/#two", 2000);
        expect(tab.kept.size).toBe(1);
        expect(takeFragment(tab, "/@a/", 3000)).toBe("");
        expect(takeFragment(tab, "/@b/", 3000)).toBe("#two");
    });
    it("a fragment too long is NOT kept, and is still not given; what was kept before is gone all the same", () => {
        const tab = keeper();
        placeForRound(tab, "/@b/#two", 500);
        expect(placeForRound(tab, `/@a/#${"x".repeat(MAX_FRAGMENT)}`, 1000)).toBe("/@a/");
        expect(tab.kept.size).toBe(0);
        expect(placeForRound(undefined, `/@a/${SECRET}`, 1000)).toBe("/@a/");
    });
    it("splits at the first #", () => {
        expect(withoutFragment("/x?y#a#b")).toEqual({ place: "/x?y", fragment: "#a#b" });
        expect(withoutFragment("/x")).toEqual({ place: "/x", fragment: "" });
    });
});

describe("back at the place: the fragment the tab kept", () => {
    it("is given at the EXACT place only, ONCE, and is then gone", () => {
        const tab = keeper();
        placeForRound(tab, `/@forum/c/dev?a=1${SECRET}`, 1000);
        expect(takeFragment(tab, "/@forum/c/dev", 2000)).toBe("");
        expect(takeFragment(tab, "/@forum/c/dev?a=2", 2000)).toBe("");
        expect(takeFragment(tab, "/@forum/c/dev?a=1", 2000)).toBe(SECRET);
        expect(tab.kept.size).toBe(0);
        expect(takeFragment(tab, "/@forum/c/dev?a=1", 2000)).toBe("");
    });
    it("for TEN MINUTES: later it is not given, and it is removed", () => {
        const tab = keeper();
        placeForRound(tab, `/@forum/${SECRET}`, 1000);
        expect(takeFragment(tab, "/@forum/", 1000 + FRAGMENT_MS + 1)).toBe("");
        expect(tab.kept.size).toBe(0);
        placeForRound(tab, `/@forum/${SECRET}`, 1000);
        expect(takeFragment(tab, "/@forum/", 1000 + FRAGMENT_MS)).toBe(SECRET);
    });
    it("what is not a record of this module's is removed and gives nothing", () => {
        for (const bad of ["{", "null", JSON.stringify({ place: "/@a/", fragment: "no-hash", at: 1 }), JSON.stringify({ place: "/@a/", fragment: "#", at: 1 }), JSON.stringify({ place: "/@a/#x", fragment: "#y", at: 1 }), JSON.stringify({ place: "/@a/", fragment: `#${"x".repeat(MAX_FRAGMENT)}`, at: 1 }), JSON.stringify({ place: "/@a/", fragment: "#y", at: 99999 })]) {
            const tab = keeper();
            tab.setItem(FRAGMENT_KEY, bad);
            expect(takeFragment(tab, "/@a/", 2000)).toBe("");
            expect(tab.kept.size).toBe(0);
        }
    });
    it("is forgotten when the person signs out", () => {
        const tab = keeper();
        placeForRound(tab, `/@forum/${SECRET}`, 1000);
        forgetFragment(tab);
        expect(tab.kept.size).toBe(0);
    });
});

describe("a page says its address: at the kept place, the kept fragment is the one that address has now", () => {
    const PLACE = "/@forum/c/dev?a=1";
    /** The storage above, and how often it was written to (an item set or removed). */
    const counting = () => {
        const tab = keeper();
        let writes = 0;
        return { ...tab, writes: () => writes, setItem: (k: string, v: string) => (writes++, tab.setItem(k, v)), removeItem: (k: string) => (writes++, tab.removeItem(k)) };
    };

    it("what the app took out of its address is NOT given back, and the place is still kept", () => {
        for (const without of [PLACE, `${PLACE}#`]) {
            const tab = keeper();
            placeForRound(tab, `${PLACE}${SECRET}`, 1000);
            fragmentNow(tab, without, 2000);
            expect(keptPlaceOf(tab, 3000), without).toBe(PLACE);
            expect(takeFragment(tab, PLACE, 3000), without).toBe("");
        }
    });
    it("another fragment said at the kept place: that one is given back, ONCE", () => {
        const tab = keeper();
        placeForRound(tab, `${PLACE}${SECRET}`, 1000);
        fragmentNow(tab, `${PLACE}#step=2`, 2000);
        expect(takeFragment(tab, PLACE, 3000)).toBe("#step=2");
        expect(takeFragment(tab, PLACE, 3000)).toBe("");
    });
    it("a place kept with NO fragment, and the page puts one on its address there: that one is kept, with the time the record had", () => {
        const tab = keeper();
        tab.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: "", at: 1000 }));
        fragmentNow(tab, `${PLACE}#step=2`, 2000);
        expect(JSON.parse(tab.kept.get(FRAGMENT_KEY)!)).toEqual({ place: PLACE, fragment: "#step=2", at: 1000 });
    });
    it("a fragment too long to keep, said at the kept place: nothing is kept, as the place for a round has it", () => {
        const tab = keeper();
        tab.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: SECRET, at: 1000 }));
        fragmentNow(tab, `${PLACE}#${"x".repeat(MAX_FRAGMENT)}`, 2000);
        expect(tab.kept.size).toBe(0);
    });
    it("the same address said again, fragment and all (the app's first word after a load): nothing is written", () => {
        const tab = counting();
        tab.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: SECRET, at: 1000 }));
        const before = tab.kept.get(FRAGMENT_KEY);
        const written = tab.writes();
        fragmentNow(tab, `${PLACE}${SECRET}`, 2000);
        expect(tab.kept.get(FRAGMENT_KEY)).toBe(before);
        expect(tab.writes()).toBe(written);
        // (A bare # is no fragment: said so at a place kept with none, nothing is written either.)
        const none = counting();
        none.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: "", at: 1000 }));
        const writtenNone = none.writes();
        fragmentNow(none, `${PLACE}#`, 2000);
        expect(none.writes()).toBe(writtenNone);
    });
    it("and after the same address said again, the way back from a sign-in still gets the fragment, ONCE", () => {
        const tab = keeper();
        placeForRound(tab, `${PLACE}${SECRET}`, 1000);
        fragmentNow(tab, `${PLACE}${SECRET}`, 2000);
        expect(takeFragment(tab, PLACE, 3000)).toBe(SECRET);
        expect(takeFragment(tab, PLACE, 3000)).toBe("");
    });
    it("said at another place (another path, the same path with no query or another, another app), with a fragment or none: the record is as it was", () => {
        for (const other of ["/@forum/c/other?a=1", "/@forum/c/dev", "/@forum/c/dev?a=2", `/@forum/c/dev?a=2${SECRET}`, "/@forum/c/dev?a=2#step=2", "/@tokens/c/dev?a=1"]) {
            const tab = keeper();
            tab.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: SECRET, at: 1000 }));
            const before = tab.kept.get(FRAGMENT_KEY);
            fragmentNow(tab, other, 2000);
            expect(tab.kept.get(FRAGMENT_KEY), other).toBe(before);
        }
    });
    // (A longer path, twice; a longer query value; one more query value.)
    it.each([["/@forum/c/dev", "/@forum/c/dev/join"], ["/@forum/c/dev", "/@forum/c/developers"], [PLACE, `${PLACE}0`], [PLACE, `${PLACE}&b=2`]])("a place that only BEGINS with the kept place is another place (kept %s, said %s): the record is as it was", (place, other) => {
        const tab = keeper();
        tab.setItem(FRAGMENT_KEY, JSON.stringify({ place, fragment: SECRET, at: 1000 }));
        const before = tab.kept.get(FRAGMENT_KEY);
        fragmentNow(tab, other, 2000);
        expect(tab.kept.get(FRAGMENT_KEY)).toBe(before);
    });
    it("the ten minutes are NOT started again by what the app says: the record keeps its time, to the last moment", () => {
        const tab = keeper();
        placeForRound(tab, `${PLACE}${SECRET}`, 1000);
        fragmentNow(tab, `${PLACE}#step=2`, 1000 + FRAGMENT_MS);
        expect(takeFragment(tab, PLACE, 1000 + FRAGMENT_MS + 1)).toBe("");
        placeForRound(tab, `${PLACE}${SECRET}`, 1000);
        fragmentNow(tab, `${PLACE}#step=2`, 1000 + FRAGMENT_MS);
        expect(takeFragment(tab, PLACE, 1000 + FRAGMENT_MS)).toBe("#step=2");
    });
    it("what is older than ten minutes, from a later time, or not a record, is removed, whatever is said", () => {
        const old = keeper();
        old.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: SECRET, at: 1000 }));
        fragmentNow(old, `${PLACE}${SECRET}`, 1000 + FRAGMENT_MS + 1);
        expect(old.kept.size).toBe(0);
        const later = keeper();
        later.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: SECRET, at: 5000 }));
        fragmentNow(later, "/@tokens/", 1000);
        expect(later.kept.size).toBe(0);
        for (const bad of ["{", "null", JSON.stringify({ place: PLACE, fragment: "no-hash", at: 1 })]) {
            const tab = keeper();
            tab.setItem(FRAGMENT_KEY, bad);
            fragmentNow(tab, PLACE, 2000);
            expect(tab.kept.size, bad).toBe(0);
        }
    });
    it("nothing kept: nothing is written; a storage that refuses to be read: nothing is removed and nothing written", () => {
        const tab = counting();
        fragmentNow(tab, `${PLACE}${SECRET}`, 1000);
        expect(tab.writes()).toBe(0);
        let touched = 0;
        const refuses = {
            getItem: (): string | null => {
                throw new Error("refused");
            },
            setItem: () => void touched++,
            removeItem: () => void touched++,
        };
        expect(() => fragmentNow(refuses, PLACE, 1000)).not.toThrow();
        expect(touched).toBe(0);
    });
    it("a storage that refuses the write: what the page took out of its address is gone all the same, and the place with it", () => {
        const tab = keeper();
        tab.setItem(FRAGMENT_KEY, JSON.stringify({ place: PLACE, fragment: SECRET, at: 1000 }));
        const full = {
            ...tab,
            setItem: () => {
                throw new Error("no room");
            },
        };
        expect(() => fragmentNow(full, PLACE, 2000)).not.toThrow();
        expect(tab.kept.size).toBe(0);
    });
    it("A VISITOR'S RELOAD, in the order main.ts calls them at a load: what the app took out of its address is not put back, and nothing the tab keeps holds it", () => {
        const tab = keeper();
        let address = `${PLACE}${SECRET}`;
        /** A load of the tab with nobody signed in, at an app's address: the kept fragment is put back onto an address that has none; then the place is kept. What was put back. */
        const load = (now: number) => {
            const at = withoutFragment(address);
            const back = at.fragment.length < 2 ? takeFragment(tab, at.place, now) : "";
            if (back) address = `${at.place}${back}`;
            placeForRound(tab, address, now);
            return back;
        };
        /** The app in front says its address: what is kept follows it, then the tab's address does. */
        const says = (here: string, now: number) => {
            fragmentNow(tab, here, now);
            address = here;
        };
        load(1000);
        expect(JSON.parse(tab.kept.get(FRAGMENT_KEY)!)).toEqual({ place: PLACE, fragment: SECRET, at: 1000 });
        // (The app's first word, as it loads: the address as it came. Then it has read the fragment and replaced its address without it.)
        says(`${PLACE}${SECRET}`, 1100);
        says(PLACE, 1200);
        const stored = [tab.kept.get(FRAGMENT_KEY)];
        // (THE RELOAD.)
        expect(load(2000)).toBe("");
        stored.push(tab.kept.get(FRAGMENT_KEY));
        // (After the app's word the place is kept with no fragment and its first time; after the reload it is kept again.)
        expect(stored).toEqual([JSON.stringify({ place: PLACE, fragment: "", at: 1000 }), JSON.stringify({ place: PLACE, fragment: "", at: 2000 })]);
    });
    it("A PAGE BEHIND ANOTHER APP takes the fragment out of its address, in the order main.ts calls them: what is kept follows it (the place, no fragment, its first time)", () => {
        const tab = keeper();
        // (A visitor's load at the place: kept with its fragment. The page's first word is the address as it came.)
        placeForRound(tab, `${PLACE}${SECRET}`, 1000);
        fragmentNow(tab, `${PLACE}${SECRET}`, 1100);
        // (Another app is brought to the front and says its own address: the tab's address is that app's from here on.)
        fragmentNow(tab, "/@tokens/", 1200);
        // (The page, behind it, has read the fragment and replaces its own address without it.)
        fragmentNow(tab, PLACE, 1300);
        expect(tab.kept.get(FRAGMENT_KEY)).toBe(JSON.stringify({ place: PLACE, fragment: "", at: 1000 }));
    });
    it("Home (main.ts): what a page says reaches it, in front or not, as the dock's address of that page's app, past the `route` case's own return; the tab's address is brought in line for the app in front alone; and it is called nowhere else", () => {
        expect(main).toMatch(/case "route": \{\s*(?:\/\/[^\n]*\n\s*)*if \(!isRoute\(m\.path\) \|\| app === KEYS_APP\) return;(?:(?!\n\s*case ")[\s\S])*?\n\s*save\(\);\s*(?:\/\/[^\n]*\n\s*)*const url = placeOf\(app, m\.path\);\s*fragmentNow\(tabKeeper\(\), url, Date\.now\(\)\);\s*if \(app === active\) \{\s*(?:\/\/[^\n]*\n\s*)*if \(url !== [^\n]*\) history\.replaceState\(null, "", url\);\s*draw\(\);\s*\}\s*return;/);
        expect(main.match(/fragmentNow\(/g)).toHaveLength(1);
    });
});

describe("Home (main.ts): no round is given this address with its fragment", () => {
    const calls = [...main.matchAll(/account\.(signIn|signUp|switchTo|manage)\(([^;]*);/g)];
    it("every sign-in, switch and \"Account & keys\" round is given placeForRound()", () => {
        expect(calls.length).toBeGreaterThanOrEqual(7);
        for (const call of calls) {
            expect(call[0], call[0]).toContain("path: placeForRound()");
            expect(call[0], call[0]).not.toMatch(/hereNow|location\.hash/);
        }
    });
    it("placeForRound is this address through the tab's keeper, and the tab's keeper is sessionStorage", () => {
        expect(main).toContain("const placeForRound = () => roundPlace(tabKeeper(), hereNow(), Date.now());");
        expect(main).toMatch(/const tabKeeper = \(\): Storage \| undefined => \{\s*try \{\s*return window\.sessionStorage;/);
    });
    it("the fragment is put back on the address before anything reads the address, and only onto an address that has none", () => {
        const back = main.indexOf('const back = location.hash.length < 2 ? takeFragment(tabKeeper(), `${location.pathname}${location.search}`, Date.now()) : "";');
        expect(back).toBeGreaterThan(0);
        expect(main.slice(back, back + 400)).toContain("if (back) history.replaceState(history.state, \"\", `${location.pathname}${location.search}${back}`);");
        // (The dock's start is called at the end of the file, after this.)
        expect(main.lastIndexOf("parse(location.pathname, location.search, location.hash)")).toBeGreaterThan(back);
        // (Who the node says is signed in reaches `start` through the gate that waits for the chain's id: by-network.ts.)
        expect(main.lastIndexOf('account.on("change", (now) => gate.said(now));')).toBeGreaterThan(back);
    });
    it("a visitor at an app's address: the place is kept in the tab as they arrive, whatever they press next", () => {
        expect(main).toMatch(/if \(!who\) \{\s*\/\/[^\n]*\n\s*const at = parse\(location\.pathname, location\.search, location\.hash\);\s*\/\/[^\n]*\n\s*if \(at\) placeForRound\(\);/);
    });
    it("Sign out forgets what the tab kept", () => {
        expect(main).toMatch(/case "sign-out":\s*(?:\/\/[^\n]*\n\s*)*forgetFragment\(tabKeeper\(\)\);/);
    });
});

describe("where the new account was going (the arrival's `next`)", () => {
    const q = (next: string) => `?welcome=alice&invite=1z&next=${encodeURIComponent(next)}`;
    it("an address of the dock's own: the app and the page, and the dock's place the tab may have kept a fragment under", () => {
        expect(nextAsked(q("home/@forum/c/dev?from=mail"))).toEqual({ app: "forum", path: "/c/dev?from=mail", key: "/@forum/c/dev?from=mail" });
        expect(nextAsked(q("home/@forum"))).toEqual({ app: "forum", path: "/", key: "/@forum" });
    });
    it("another app's own address: the app and the page", () => {
        expect(nextAsked(q("forum/c/dev"))).toEqual({ app: "forum", path: "/c/dev" });
    });
    it("NOTHING AFTER A # IS READ: a private part never comes from an address that was sent", () => {
        expect(nextAsked(q("home/@forum/c/dev#invite=stolen"))).toEqual({ app: "forum", path: "/c/dev", key: "/@forum/c/dev" });
        expect(nextAsked(q("forum/c/dev#x"))).toEqual({ app: "forum", path: "/c/dev" });
    });
    it("nothing: no destination, the dock's own first page, what is not an app or a route, one too long", () => {
        for (const bad of ["", "home/", "home/x", "home", "Forum/x", "forum", "forum//evil.example/", "home/@Forum/x", `forum/${"a".repeat(1600)}`]) expect(nextAsked(q(bad)), bad).toBeUndefined();
        expect(nextAsked("?welcome=alice&invite=1z")).toBeUndefined();
    });
    it("AN INVITATION THAT CARRIES NO DESTINATION (a person's): the place this tab kept is the destination, by the same rules", () => {
        expect(nextKept("/@forum/c/dev/join?x=1")).toEqual({ app: "forum", path: "/c/dev/join?x=1", key: "/@forum/c/dev/join?x=1" });
        for (const none of [undefined, "/", "/?welcome", "/@Forum/x", "/x"]) expect(nextKept(none), String(none)).toBeUndefined();
    });
    it("Home opens it INSTEAD OF the welcome, with the kept fragment, and the welcome waits for the dock's own page", () => {
        expect(main).toContain("const next = asked && !wanted ? (nextAsked(location.search) ?? nextKept(keptPlaceOf(tabKeeper(), Date.now()))) : undefined;");
        expect(main).toContain('const nextPath = next ? `${next.path}${next.key === undefined ? "" : takeFragment(tabKeeper(), next.key, Date.now())}` : "";');
        expect(main).toMatch(/if \(next\) show\(next\.app, nextPath, true\);\s*else if \(!wanted && location\.pathname === "\/" && \(welcomeUnderWay\(desk\.welcome\) \|\| waitingWelcomeFires\(desk\.welcome, \{ settings: !!settingsAt\(location\.pathname, location\.hash\) \}\)\)\) stepWelcome\(\);/);
        // (WHICH WELCOME IS KEPT, by what desk.ts `arrivalWelcome` answers: on its way somewhere it waits; going nowhere it does not.)
        expect(arrivalWelcome({ at: 0 }, true)).toEqual({ at: 0, later: true });
        expect(arrivalWelcome({ at: 0 }, false)).toEqual({ at: 0 });
        // (The address is cleaned of it either way: what `next` said is not left in the bar.)
        expect(main.indexOf("const next = asked && !wanted")).toBeLessThan(main.indexOf('if (asked) history.replaceState(null, "", "/");'));
    });
    it("a welcome that waits is kept with the desk, is not ended by where the person goes, and starts at the dock's own page", () => {
        expect(welcomeLater({ at: 0 })).toEqual({ at: 0, later: true });
        const stored = read(JSON.stringify({ v: 1, desks: { bob: { open: [], routes: {}, welcome: { at: 0, later: true } }, carol: { open: [], routes: {}, welcome: { at: 0, later: "yes" } } } }));
        expect(stored.desks.bob.welcome).toEqual({ at: 0, later: true });
        expect(stored.desks.carol.welcome).toEqual({ at: 0 });
        // (Not ended by where the person goes: by what the rule does to the desk, desk.ts `welcomeEnds`.)
        expect(welcomeEnds(stored.desks.bob)).toBe(false);
        expect(stored.desks.bob.welcome).toEqual({ at: 0, later: true });
        expect(main).toContain("const welcomeStep = () => (desk.welcome && !desk.welcome.later ? welcomeSteps(");
        expect(main).toMatch(/draw\(\);\s*(?:\/\/[^\n]*\n\s*)+if \(who && waitingWelcomeFires\(desk\.welcome, \{ settings: !!settingsAt\(location\.pathname, location\.hash\) \}\)\) stepWelcome\(\);\n\};/);
        expect(main).toMatch(/if \(desk\.welcome\.later\) \{\s*delete desk\.welcome\.later;\s*save\(\);/);
    });
});

describe("the dock's line over the store's page, for a link with a private part", () => {
    const at = { app: "forum", path: `/c/dev?from=mail${SECRET}`, name: "Forum" };
    it("says who and what to do in plain words, and NO WORD OF IT HAS THE PRIVATE PART OR THE PLACE", () => {
        const words = carriedWords(at);
        expect(words.said).toBe("You were sent a link to @forum. Add it to open the link.");
        expect(carriedWords({ ...at, name: "Town Square" }).said).toBe('You were sent a link to @forum ("Town Square"). Add it to open the link.');
        expect(JSON.stringify(words)).not.toContain(SECRET.slice(1));
        expect(JSON.stringify(words)).not.toContain("invite=");
        expect(words.said).not.toContain("/c/dev");
    });
    it("behind Details: the place without the private part, and that there is one", () => {
        const words = carriedWords(at);
        expect(words.details).toBe("Details");
        expect(words.where).toBe("/c/dev?from=mail");
        expect(words.hidden).toBe(" and a private part of the link");
        expect(carriedWords({ ...at, path: "/c/dev" }).hidden).toBe("");
        expect(carriedWords({ ...at, path: "/c/dev#" }).hidden).toBe("");
        expect(carriedWords({ ...at, how: "pressed" }).hidden).toBe(" and a part that is not shown");
    });
    it("is drawn so: the plain sentence, then a closed Details with the place", () => {
        expect(main).toContain('const details = el("details", {}, el("summary", {}, words.details), el("span", {}, words.then, " ", el("code", { id: "carried-where" }, words.where), words.hidden, words.after));');
        expect(main).toContain('line.replaceChildren(el("p", { class: "grow" }, el("b", {}, words.said), " ", details), el("button"');
        expect(main).not.toMatch(/el\("details", \{[^}]*open/);
    });
    it("a place is kept with its private part: the part that is shown is held to the line's length, the private part to a bound of its own", () => {
        expect(partsOf(at.path)).toEqual({ shown: "/c/dev?from=mail", hidden: SECRET });
        const shown = `/${"a".repeat(MAX_SHOWN_PATH - 1)}`;
        expect(keptPlace(`${shown}${SECRET}`)).toEqual({ path: `${shown}${SECRET}` });
        expect(keptPlace(`${shown}a${SECRET}`).path).toBe("/");
        expect(keptPlace(`/x#${"s".repeat(MAX_HIDDEN_PART - 1)}`).path).toBe(`/x#${"s".repeat(MAX_HIDDEN_PART - 1)}`);
        expect(keptPlace(`/x#${"s".repeat(MAX_HIDDEN_PART)}`)).toEqual({ path: "/", cut: MAX_HIDDEN_PART + 3 });
    });
});
