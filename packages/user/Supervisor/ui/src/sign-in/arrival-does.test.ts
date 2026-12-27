// AN ARRIVAL AT THE SIGN-IN PAGE, AND THE EIGHT SECONDS AFTER A SESSION IT POSTED (arrival-does.ts; gofractally/psibase#3394).
//
// WHAT IS HELD HERE: the rule row by row (`arrivalDoes`), and the tab's three notes as the page writes, takes and
// reads them (`noteRound`, `takeNotes`, `settleArrival`, `forgetNotes`), in the page's own order, on a played storage
// with the time handed in. WHAT AN ARRIVAL SAYS OF ITSELF is asked of the page's own two checks, real: the key
// round's rule (key-again.ts `keyRound`) and the quiet round's (quiet.ts `isQuietRound`).
//
// And the one write that is not the page's: the mark where the last step posts by itself (last-step.ts), with that
// module loaded as the page loads it. NOT HELD HERE: the page's own lines that hand the rule its facts and do what it
// answers (main.ts). The page cannot be loaded in a test; a walk on a node shows them.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type ArrivalDoes, type Cause, LET_MS, type Notes, POSTED_MS, arrivalDoes, causeOf, forgetNotes, noteRound, notesFor, settleArrival, takeNotes } from "./arrival-does";
import { isDockRound, keyRound, whyOf } from "./key-again";
import { isQuietRound } from "./quiet";

const T0 = 1_800_000_000_000;

type Tab = Pick<Storage, "getItem" | "setItem" | "removeItem">;
/** The tab's own storage, played. */
const storage = (): Tab & { kept: Map<string, string> } => {
    const kept = new Map<string, string>();
    return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, value), removeItem: (key) => void kept.delete(key), kept };
};

const HOME = notesFor("home");
const TOKENS = notesFor("tokens");

/** What the vault's frame in the page keeps for the account, as the page hands it to the rule (main.ts `keptKey`). */
type Kept = { vault: boolean | undefined; replaced: boolean };
const KEY_KEPT: Kept = { vault: true, replaced: false };
const NO_KEY: Kept = { vault: false, replaced: false };
const NOT_ASKED: Kept = { vault: undefined, replaced: false };
const REPLACED: Kept = { vault: true, replaced: true };
const EVERY_KEPT = [KEY_KEPT, NO_KEY, NOT_ASKED, REPLACED];
const EITHER = [false, true];
const EVERY_CAUSE: Cause[] = ["key-round", "quiet", "none"];

/**
 * THE TAB ARRIVES at `now`, saying `cause` of itself, with nobody having pressed: the notes are read (the mark TAKEN),
 * the rule is asked, and the arrival's own note is left. The page's own order (main.ts `begin`).
 */
const arrive = (tab: Tab, notes: Notes, now: number, cause: Cause, kept: Kept = NO_KEY): ArrivalDoes =>
    settleArrival(tab, notes, now, { pressed: false, ...takeNotes(tab, notes, now), cause, ...kept });

/** A round into the app whose session IS POSTED at `now`: it entered a moment before. */
const posted = (tab: Tab, notes: Notes, now: number): void => {
    noteRound(tab, notes, "enters", now - 400);
    noteRound(tab, notes, "posts", now);
};

/**
 * WHAT AN ARRIVAL WITH `address` SAYS OF ITSELF, by the page's own checks: the quiet round's, and for `refresh=1` the
 * key round's. PLAYED: the account this page's record has the app entered as (`recorded`), the note of a missing key
 * the supervisor's frame left (`missing`), and that the app's pages keep the vault's storage apart.
 */
const causeAt = async (address: string, tab: Tab, now: number, world: { recorded?: string; missing?: string } = {}): Promise<Cause> => {
    const query = new URLSearchParams(address);
    const app = query.get("app") ?? "";
    const quiet = isQuietRound(query, tab, app, now);
    if (!query.has("refresh")) return causeOf(undefined, quiet);
    const round = await keyRound({
        dock: isDockRound(query, app),
        why: whyOf(query),
        locked: () => undefined,
        missing: () => world.missing,
        isName: (name) => /^[a-z][a-z0-9-]{0,17}$/.test(name),
        recorded: world.recorded,
        unlockable: true,
        apart: async () => true,
        withRequest: query.has("enter"),
        tab,
        keyNow: async () => ({ owner: "0", active: "0" }),
    });
    return causeOf(round.does, quiet);
};

// THE ROAD AS IT WAS WALKED. A person is signed in to Home, in a browser that keeps each site's storage apart.
//   - The page posts the session into Home.
//   - (1) Three seconds later the dock makes its own round for a device that cannot sign, with the vault's request:
//     a key round. It goes on, the round enters, and it ends at the vault's own page, which asks. NOTHING IS POSTED.
//   - (2) The person comes away from the question by typing Home's address, and Home looks quietly, three seconds
//     after that.
const walkedRoad = async () => {
    const tab = storage();
    posted(tab, HOME, T0);
    const dock = arrive(tab, HOME, T0 + 3000, await causeAt("app=home&path=%2F&refresh=1&asked=1&enter=r1&why=no-key", tab, T0 + 3000, { recorded: "alice" }));
    noteRound(tab, HOME, "enters", T0 + 3200);
    const look = arrive(tab, HOME, T0 + 6000, await causeAt("app=home&path=%2F&quiet=1&enter=r2", tab, T0 + 6000, { recorded: "alice" }));
    return { dock, look, tried: tab.getItem(HOME.retried) };
};

describe("THE WALKED ROAD: a tab that left for the vault's question was not sent into the app", () => {
    it("HOME'S QUIET LOOK, after the person came away from the vault's question, IS AN ORDINARY ARRIVAL: never one that Home sent back, and never the stop screen", async () => {
        // FAULT: the mark written where the round ENTERS. FAULT: the mark not taken by the arrival that read it. (Each: "stops".)
        expect((await walkedRoad()).look).toBe("ordinary");
    });

    it("the dock's own round before it, inside the eight seconds of the post, goes on as the key round it is", async () => {
        // FAULT: the cause ignored (the round is judged as Home sending the tab back: "goes-on", and "anew" with a key kept).
        expect((await walkedRoad()).dock).toBe("key-round");
    });

    it("and nothing on the road is noted as the one try the page makes by itself", async () => {
        // FAULT: the cause ignored; the let-through noted under the try's name.
        expect((await walkedRoad()).tried).toBeNull();
    });
});

describe("A KEY ROUND INSIDE THE EIGHT SECONDS goes on as what it says, once in 32 seconds", () => {
    it("it is let through whatever the vault's frame keeps: nothing is ended, and it is not noted as the page's one try", () => {
        for (const kept of EVERY_KEPT) {
            const tab = storage();
            posted(tab, HOME, T0);
            // FAULT: the exemption dropped (a key kept: "anew", which ends the app's session; none: "goes-on"; a replaced one: "replaced").
            expect(arrive(tab, HOME, T0 + 2000, "key-round", kept), JSON.stringify(kept)).toBe("key-round");
            // FAULT: the let-through noted under the try's name.
            expect(tab.getItem(HOME.retried), JSON.stringify(kept)).toBeNull();
        }
    });

    it("THE BOUND: the next one inside the eight seconds of a post, under 32 seconds after it, ends at the page's own no-key screen", () => {
        const tab = storage();
        posted(tab, HOME, T0);
        arrive(tab, HOME, T0 + 2000, "key-round");
        // (The keys were placed on the way, and the session was posted from the vault's page.)
        posted(tab, HOME, T0 + 5000);
        // FAULT: the let-through not noted (this one goes on too, and every one after it).
        expect(arrive(tab, HOME, T0 + 8000, "key-round")).toBe("says");
    });

    it("the bound stands for 32 seconds from the let-through, to the millisecond; after that one is let through again", () => {
        const next = (after: number) => {
            const tab = storage();
            posted(tab, HOME, T0);
            arrive(tab, HOME, T0 + 1000, "key-round");
            posted(tab, HOME, T0 + 1000 + after - 500);
            return arrive(tab, HOME, T0 + 1000 + after, "key-round");
        };
        // FAULT: the let-through's note read for the eight seconds only.
        expect(next(LET_MS - 1)).toBe("says");
        // FAULT: the note read at 32 seconds too.
        expect(next(LET_MS)).toBe("key-round");
    });

    it("WHAT STOPS LEAVES NO NOTE OF ITS OWN: the 32 seconds run from the let-through, however often the tab arrives meanwhile", () => {
        const tab = storage();
        posted(tab, HOME, T0);
        arrive(tab, HOME, T0 + 1000, "key-round");
        posted(tab, HOME, T0 + 2000);
        arrive(tab, HOME, T0 + 3000, "key-round");
        // FAULT: the no-key screen noted as a let-through (an app that keeps sending is never let through again, and neither is the person).
        expect(tab.getItem(HOME.let)).toBe(String(T0 + 1000));
    });
});

describe("WHAT MUST STILL STOP", () => {
    it("NO CAUSE, TWICE: the page tries once more by itself, then stops, as it did", () => {
        const none = storage();
        posted(none, HOME, T0);
        // FAULT: the try made although no key is kept ("anew").
        expect(arrive(none, HOME, T0 + 2000, "none", NO_KEY)).toBe("goes-on");
        posted(none, HOME, T0 + 4000);
        // FAULT: the try not noted.
        expect(arrive(none, HOME, T0 + 6000, "none", NO_KEY)).toBe("stops");
        // FAULT: the stop noted as a try (the 32 seconds never end for a tab that keeps arriving).
        expect(none.getItem(HOME.retried)).toBe(String(T0 + 2000));
        const kept = storage();
        posted(kept, HOME, T0);
        // FAULT: nothing made anew where a key is kept ("goes-on").
        expect(arrive(kept, HOME, T0 + 2000, "none", KEY_KEPT)).toBe("anew");
        posted(kept, HOME, T0 + 4000);
        // FAULT: the try not noted where the login is made anew.
        expect(arrive(kept, HOME, T0 + 6000, "none", KEY_KEPT)).toBe("stops");
    });

    it("QUIET, THREE TIMES IN A ROW (an app that adds `quiet=1` to its own sending): ordinary, let through once, stopped", () => {
        const tab = storage();
        // FAULT: an arrival judged where no session was posted.
        expect(arrive(tab, HOME, T0, "quiet", KEY_KEPT)).toBe("ordinary");
        posted(tab, HOME, T0 + 1000);
        // FAULT: the quiet round sent to the rows of no cause ("anew": a round nobody pressed for ends the app's session).
        expect(arrive(tab, HOME, T0 + 3000, "quiet", KEY_KEPT)).toBe("quiet-round");
        posted(tab, HOME, T0 + 4000);
        // FAULT: the let-through's note never read.
        expect(arrive(tab, HOME, T0 + 6000, "quiet", KEY_KEPT)).toBe("stops");
    });

    it("QUIET, NO CAUSE, QUIET: each note is read by its own kind, and the third arrival is stopped", () => {
        const tab = storage();
        posted(tab, HOME, T0);
        arrive(tab, HOME, T0 + 2000, "quiet");
        posted(tab, HOME, T0 + 4000);
        // FAULT: the let-through noted as the try, or its note read for an arrival with no cause ("stops").
        expect(arrive(tab, HOME, T0 + 6000, "none")).toBe("goes-on");
        posted(tab, HOME, T0 + 8000);
        // FAULT: the let-through's note never read; the try's note written over it.
        expect(arrive(tab, HOME, T0 + 10_000, "quiet")).toBe("stops");
    });

    it("NO CAUSE, QUIET, NO CAUSE: the same from the other side", () => {
        const tab = storage();
        posted(tab, HOME, T0);
        arrive(tab, HOME, T0 + 2000, "none");
        posted(tab, HOME, T0 + 4000);
        // FAULT: the try's note read for an arrival with a cause ("stops").
        expect(arrive(tab, HOME, T0 + 6000, "quiet")).toBe("quiet-round");
        posted(tab, HOME, T0 + 8000);
        // FAULT: the try's note taken out by the let-through.
        expect(arrive(tab, HOME, T0 + 10_000, "none")).toBe("stops");
    });

    it("A KEY ROUND AND A QUIET ROUND SHARE THE ONE LET-THROUGH: a second arrival with a cause is not let through, whichever cause it says", () => {
        const first = storage();
        posted(first, HOME, T0);
        arrive(first, HOME, T0 + 2000, "key-round");
        posted(first, HOME, T0 + 4000);
        // FAULT: a note for each cause (a let-through for each in turn).
        expect(arrive(first, HOME, T0 + 6000, "quiet")).toBe("stops");
        const other = storage();
        posted(other, HOME, T0);
        arrive(other, HOME, T0 + 2000, "quiet");
        posted(other, HOME, T0 + 4000);
        // FAULT: a note for each cause.
        expect(arrive(other, HOME, T0 + 6000, "key-round")).toBe("says");
    });
});

describe("THE RULE, ROW BY ROW (`arrivalDoes`)", () => {
    it("NO ROW GIVES AN ARRIVAL WITH A CAUSE WHAT ENDS A SESSION: inside the eight seconds it is let through or it is not, whatever is kept and whatever was tried", () => {
        for (const kept of EVERY_KEPT)
            for (const retried of EITHER) {
                const said = JSON.stringify({ ...kept, retried });
                const row = (cause: Cause, under: boolean) => arrivalDoes({ pressed: false, inside: true, cause, let: under, retried, ...kept });
                // FAULT: the key round sent to the rows of no cause.
                expect(row("key-round", false), said).toBe("key-round");
                // FAULT: the bound not held for a key round.
                expect(row("key-round", true), said).toBe("says");
                // FAULT: the quiet round sent to the rows of no cause ("anew" where a key is kept).
                expect(row("quiet", false), said).toBe("quiet-round");
                // FAULT: the bound not held for a quiet round.
                expect(row("quiet", true), said).toBe("stops");
            }
    });

    it("THE PERSON'S OWN PRESS comes first, whatever else is so", () => {
        for (const kept of EVERY_KEPT)
            for (const cause of EVERY_CAUSE)
                for (const inside of EITHER)
                    for (const under of EITHER)
                        for (const retried of EITHER)
                            // FAULT: the press judged after the eight seconds (a press inside them is stopped again).
                            expect(arrivalDoes({ pressed: true, inside, cause, let: under, retried, ...kept }), JSON.stringify({ ...kept, cause, inside, under, retried })).toBe("pressed");
    });

    it("OUTSIDE THE EIGHT SECONDS (no mark was taken) an arrival is ordinary, whatever it says and whatever the two notes hold", () => {
        for (const kept of EVERY_KEPT)
            for (const cause of EVERY_CAUSE)
                for (const under of EITHER)
                    for (const retried of EITHER)
                        // FAULT: the two notes read where no mark was taken (a quiet look half a minute after a let-through is stopped).
                        expect(arrivalDoes({ pressed: false, inside: false, cause, let: under, retried, ...kept }), JSON.stringify({ ...kept, cause, under, retried })).toBe("ordinary");
    });

    it("NO CAUSE, INSIDE: as it was (once-more.ts `sentBack`), and the let-through's note decides nothing for it", () => {
        for (const under of EITHER) {
            const row = (retried: boolean) => EVERY_KEPT.map((kept) => arrivalDoes({ pressed: false, inside: true, cause: "none", let: under, retried, ...kept }));
            // (In the order of `EVERY_KEPT`: a key kept, none, the vault not asked, a kept key that was replaced.)
            // FAULT: what the vault's frame keeps not handed on as it is (a key taken as kept; a key taken as not kept).
            expect(row(false), String(under)).toEqual(["anew", "goes-on", "goes-on", "replaced"]);
            // FAULT: the try not handed on.
            expect(row(true), String(under)).toEqual(["stops", "stops", "stops", "replaced"]);
        }
    });
});

describe("THE CAUSE IS SOMETHING THE PAGE CHECKS, never a word in an address", () => {
    it("`why=no-key` in the address of an app that is not the dock, with no note of the supervisor's frame: NO CAUSE, and the arrival is judged as one the app sent back", async () => {
        const tab = storage();
        posted(tab, TOKENS, T0);
        const said = await causeAt("app=tokens&path=%2F&refresh=1&asked=1&enter=r1&why=no-key", tab, T0 + 2000, { recorded: "alice" });
        // FAULT: `why` taken as a cause by itself (key-again.ts `keyRoad` reading it for any app).
        expect(said).toBe("none");
        // FAULT: the same ("key-round": an app's own address lets itself through).
        expect(arrive(tab, TOKENS, T0 + 2000, said, KEY_KEPT)).toBe("anew");
    });

    it("the same address for the dock is a key round; so is, for any app, an arrival for which the supervisor's frame left its own note of a missing key", async () => {
        // FAULT: the round that goes on to place the keys not taken as a cause.
        expect(await causeAt("app=home&path=%2F&refresh=1&asked=1&enter=r1&why=no-key", storage(), T0, { recorded: "alice" })).toBe("key-round");
        expect(await causeAt("app=tokens&path=%2F&refresh=1&enter=r1", storage(), T0, { missing: "alice" })).toBe("key-round");
    });

    it("a round an app's page started by itself is a quiet round; a person's press is no cause", async () => {
        const tab = storage();
        // FAULT: the quiet round not taken as a cause.
        expect(await causeAt("app=tokens&path=%2F&quiet=1", tab, T0)).toBe("quiet");
        // FAULT: every arrival that is no key round taken for a quiet one.
        expect(await causeAt("app=tokens&path=%2F&asked=1", tab, T0 + 6000)).toBe("none");
    });

    it("THE KEY ROUND FIRST where an arrival is both; and no other end of a key round is a cause", () => {
        // FAULT: the quiet round first.
        expect(causeOf("placing", true)).toBe("key-round");
        // FAULT: every end of a key round taken as a cause.
        expect((["ordinary", "unlock", "enter-anew", "passkey", "says"] as const).map((does) => causeOf(does, false))).toEqual(["none", "none", "none", "none", "none"]);
        // FAULT: the quiet round read only where the key round's rule was not asked.
        expect((["ordinary", "unlock", "enter-anew", "passkey", "says"] as const).map((does) => causeOf(does, true))).toEqual(["quiet", "quiet", "quiet", "quiet", "quiet"]);
    });
});

describe("THE TAB'S THREE NOTES", () => {
    it("are kept under these names: the mark's and the try's as they were (a walk sets them by hand), the let-through's beside them", () => {
        // FAULT: a name changed.
        expect(notesFor("home")).toEqual({ posted: "psibase.sign-in.returned.home", let: "psibase.sign-in.let-through.home", retried: "psibase.sign-in.retried.home" });
    });

    it("EACH IS ONE APP'S: a session posted into another app is no mark for this one", () => {
        const tab = storage();
        posted(tab, TOKENS, T0);
        // FAULT: one name for every app.
        expect(takeNotes(tab, HOME, T0 + 1000).inside).toBe(false);
        // FAULT: nothing written where the session is posted.
        expect(takeNotes(tab, TOKENS, T0 + 1000).inside).toBe(true);
    });

    it("R1. THE MARK IS WRITTEN WHERE THE SESSION IS POSTED, and at no other step of a round", () => {
        const tab = storage();
        noteRound(tab, HOME, "enters", T0);
        // FAULT: the mark written where the round enters.
        expect(takeNotes(tab, HOME, T0 + 1000).inside).toBe(false);
        noteRound(tab, HOME, "posts", T0 + 2000);
        // FAULT: nothing written where the session is posted.
        expect(takeNotes(tab, HOME, T0 + 3000).inside).toBe(true);
    });

    it("R1. THE MARK IS TAKEN BY THE FIRST ARRIVAL THAT READS IT: a second arrival is not straight back from a post the first answered for", () => {
        const tab = storage();
        noteRound(tab, HOME, "posts", T0);
        takeNotes(tab, HOME, T0 + 1000);
        // FAULT: the mark read and left.
        expect(takeNotes(tab, HOME, T0 + 2000).inside).toBe(false);
    });

    it("the mark stands for eight seconds, to the millisecond", () => {
        const inside = (after: number) => {
            const tab = storage();
            noteRound(tab, HOME, "posts", T0);
            return takeNotes(tab, HOME, T0 + after).inside;
        };
        // FAULT: a shorter time.
        expect(inside(POSTED_MS - 1)).toBe(true);
        // FAULT: eight seconds counted in.
        expect(inside(POSTED_MS)).toBe(false);
    });

    it("the try's note and the let-through's stand for 32 seconds each, to the millisecond", () => {
        const read = (name: "retried" | "let", after: number) => {
            const tab = storage();
            tab.setItem(HOME[name], String(T0));
            return takeNotes(tab, HOME, T0 + after)[name];
        };
        // FAULT: the try's note read for the eight seconds only; read at 32 seconds too.
        expect(read("retried", LET_MS - 1)).toBe(true);
        expect(read("retried", LET_MS)).toBe(false);
        // FAULT: the same of the let-through's.
        expect(read("let", LET_MS - 1)).toBe(true);
        expect(read("let", LET_MS)).toBe(false);
    });

    it("what the tab keeps under a note's name that is no time is no note", () => {
        for (const text of ["", "soon", "{}"]) {
            const tab = storage();
            for (const name of [HOME.posted, HOME.let, HOME.retried]) tab.setItem(name, text);
            // FAULT: a note taken for standing because something is kept under its name.
            expect(takeNotes(tab, HOME, T0), JSON.stringify(text)).toEqual({ inside: false, let: false, retried: false });
        }
    });

    it("THE PERSON'S OWN PRESS ENDS ALL THREE (`forgetNotes`): what comes after it is judged afresh", () => {
        const mark = storage();
        posted(mark, HOME, T0);
        forgetNotes(mark, HOME);
        // FAULT: the mark left at the press.
        expect(arrive(mark, HOME, T0 + 1000, "none")).toBe("ordinary");
        const tried = storage();
        posted(tried, HOME, T0);
        arrive(tried, HOME, T0 + 1000, "none");
        forgetNotes(tried, HOME);
        posted(tried, HOME, T0 + 3000);
        // FAULT: the try's note left at the press ("stops").
        expect(arrive(tried, HOME, T0 + 4000, "none")).toBe("goes-on");
        const through = storage();
        posted(through, HOME, T0);
        arrive(through, HOME, T0 + 1000, "quiet");
        forgetNotes(through, HOME);
        posted(through, HOME, T0 + 3000);
        // FAULT: the let-through's note left at the press ("stops").
        expect(arrive(through, HOME, T0 + 4000, "quiet")).toBe("quiet-round");
    });
});

describe("WHERE THE LAST STEP POSTS BY ITSELF (last-step.ts): back from the vault's own page", () => {
    const at = (app: string) => `https://${app}.net.test:8443`;
    const BACK = `${at("supervisor")}/sign-in.html?app=tokens&path=%2F`;
    const HAND_OVER = "psibase.sign-in.hand-over.v1";
    /** The record as main.ts keeps it before the visitor leaves for the vault's own page (last-step.ts `HandOver`). */
    const kept = (over: Record<string, unknown> = {}) => ({ token: "t0", exp: 2_000_000_000, visitorOnly: false, app: "tokens", path: "/", at: T0, action: `${at("tokens")}/common/accept-session`, back: BACK, ...over });
    /**
     * The page's first module, loaded at `url` at the time T0 with `record` in the tab's storage. `marks`: what the
     * tab kept under the mark's name for tokens AT THE MOMENT EACH FORM WENT. `after`: what it keeps there afterwards.
     */
    const load = async (url: string, record: Record<string, unknown>) => {
        vi.useFakeTimers({ toFake: ["Date"] });
        vi.setSystemTime(T0);
        vi.resetModules();
        (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);
        window.sessionStorage.clear();
        window.sessionStorage.setItem(HAND_OVER, JSON.stringify(record));
        const marks: (string | null)[] = [];
        const submit = vi.spyOn(HTMLFormElement.prototype, "submit").mockImplementation(() => void marks.push(window.sessionStorage.getItem(TOKENS.posted)));
        await import("./last-step");
        submit.mockRestore();
        return { marks, after: window.sessionStorage.getItem(TOKENS.posted) };
    };
    afterEach(() => {
        vi.useRealTimers();
    });

    it("the session is posted at once, AND THE TAB'S MARK IS WRITTEN AS THE FORM GOES, with the time of the post", async () => {
        const done = await load(`${BACK}&vg=1`, kept());
        // FAULT: nothing written where the last step posts by itself; the mark written after the form went.
        expect(done.marks).toEqual([String(T0)]);
    });

    it("UNDER THE APP'S NAME AS THE ADDRESS HAS IT, which is the name the page reads the mark by, whatever name the record has for the app", async () => {
        const done = await load(`${BACK}&vg=1`, kept({ app: "www" }));
        // FAULT: the mark written under the record's name for the app.
        expect(done.marks).toEqual([String(T0)]);
    });

    it("A RETURN THAT IS NOT POSTED WRITES NO MARK: the record was kept for another address, and the load is left to the page", async () => {
        const done = await load(`${BACK}&vg=1`, kept({ back: `${BACK}&more=1` }));
        // FAULT: the mark written before the load is known to post.
        expect(done).toEqual({ marks: [], after: null });
    });
});
