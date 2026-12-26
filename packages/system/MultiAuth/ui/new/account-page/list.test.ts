// `/` OF THE SERVICE'S SITE WITH NOTHING IN ITS ADDRESS LEADS TO THE LIST OF THE PERSON'S ACCOUNTS (the app's first
// page; where that is, is auth-multi's own to say: ../../site/page-config.js `list`). The account page's own module
// (packages/system/AuthSig/ui/site/main.js) as it is, over ../../site/hooks.js as it is and over auth-multi's
// page-config.js as it is served; what is played is the client plugin's reads, the dock and the tab.
//
// THE LIST TAKES THIS PAGE'S PLACE, AND NO STEP OF HISTORY IS ADDED: Back from the list leads to where the person was
// before, never here again (from where they would be sent on to the list once more).
//   - in Home's frame the dock is asked to load the list in place of this page (the library's `dock.go`; the dock
//     puts the list's address in the place of this one);
//   - in a tab of its own the address is replaced (`location.replace`), never assigned.
// Held too: an address that NAMES something which is no account is asked "Which account?" as before; the page that is
// told a shared account is that account's as before; and where the dock refuses, the page is not left blank.
//
// THE PAGE THAT IS TOLD A SHARED ACCOUNT BECOMES THAT ACCOUNT'S IN PLACE, BY ITSELF: the account's address takes the
// place of the one that named none, no entry is added, and the page is drawn for it while it is told of no change of
// the fragment (`deaf`).
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../../site/hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

/** A person; and an account the service has a record of. */
const [ME, SHARED] = ["alice", "larimerllc"];

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
const q = (selector: string) => page().querySelector<HTMLElement>(selector);

/**
 * While true the page is told of no change of the fragment: `hashchange` is stopped here, ahead of the page's own
 * listener (the page is loaded after). (This DOM says `hashchange` at `replaceState` too, which no browser does.)
 */
let deaf = false;
window.addEventListener("hashchange", (event) => void (deaf && event.stopImmediatePropagation()));

/** Each time the dock was asked to go on, and each time the tab's address was replaced or assigned. */
let asked: string[] = [];
let replaced: string[] = [];
let assigned: string[] = [];

/** Opens the page at `fragment`, as `who`, in Home's frame or in a tab of its own. */
const open = async (fragment: string, who: string, ownsTab: boolean) => {
    world.hooks = hooks;
    world.ownsTab = ownsTab;
    world.change(null);
    await settle();
    location.hash = fragment;
    await settle();
    asked = [];
    replaced = [];
    assigned = [];
    world.change(who);
    await settle();
};

beforeAll(async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    world.hooks = hooks;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(() => {
    world.preLoadPlugins = async () => {};
    world.read = async (method, args) => {
        // (The service has a record of the shared account, and of no person.)
        if (method === "record") return args.account === SHARED ? { account: SHARED, status: "ok", members: [], invited: [], approvals_needed: "1", approvers: "1", control_needed: "1", lifetime: "604800", changes: "1", changed: "2026-12-14T02:15:00", your_level: "approve" } : null;
        if (method === "names") return args.accounts;
        if (method === "waiting_count") return 0;
        if (method === "may_act") return "approve";
        return [];
    };
    world.go = async (href) => void asked.push(href);
    // (The tab goes nowhere in a test: what it was asked is kept. A place on this same page is gone to as it is.)
    const replace = location.replace.bind(location);
    vi.spyOn(location, "replace").mockImplementation((to: string | URL) => (String(to).startsWith("#") ? replace(to) : void replaced.push(String(to))));
    vi.spyOn(location, "assign").mockImplementation((to: string | URL) => void assigned.push(String(to)));
});
afterEach(() => {
    vi.restoreAllMocks();
    world.ownsTab = true;
    deaf = false;
});

describe("the service's site with nothing in its address", () => {
    it("in Home's frame asks the dock for the list of the person's accounts in place of this page, once, and draws no question", async () => {
        await open("", ME, false);
        expect(asked).toEqual(["/new.html"]);
        expect([replaced, assigned]).toEqual([[], []]);
        expect(q(`[data-card="no-account"]`)).toBeNull();
    });

    it("in a tab of its own replaces its address with the list's: no step of history is added, and the dock is not asked", async () => {
        await open("", ME, true);
        expect(replaced).toEqual(["/new.html"]);
        expect([asked, assigned]).toEqual([[], []]);
        expect(q(`[data-card="no-account"]`)).toBeNull();
    });

    it("is the same with a fragment that says nothing (“#/”)", async () => {
        await open("#/", ME, false);
        expect(asked).toEqual(["/new.html"]);
    });

    it("is not left blank where the dock refuses: the question is drawn", async () => {
        world.go = async (href) => {
            asked.push(href);
            throw new Error("refused");
        };
        await open("", ME, false);
        expect(asked).toEqual(["/new.html"]);
        expect(q(`[data-card="no-account"] h3`)?.textContent).toBe("Which account?");
    });
});

describe("what is as it was", () => {
    it("an address that names something which is no account is asked “Which account?”, and nobody is taken anywhere", async () => {
        await open("#/%23kqeh35ftkuwaa/waiting", ME, false);
        expect(q(`[data-card="no-account"] h3`)?.textContent).toBe("Which account?");
        expect([asked, replaced, assigned]).toEqual([[], [], []]);
    });

    it("the page that is told a shared account is that account's own, and nobody is taken to the list", async () => {
        await open("", SHARED, false);
        expect(location.hash).toBe(`#/${SHARED}/people`);
        expect([asked, replaced, assigned]).toEqual([[], [], []]);
    });

    it("the page that is told a shared account becomes that account's IN PLACE and by itself: its address in the place of the one that named none, no entry added, the account drawn, with no change of the fragment said to it", async () => {
        deaf = true;
        const [push, inPlace] = [vi.spyOn(history, "pushState"), vi.spyOn(history, "replaceState")];
        await open("", SHARED, false);
        expect([location.hash, q("h1[data-account]")?.dataset.account, q("#tab")?.dataset.tab]).toEqual([`#/${SHARED}/people`, SHARED, "people"]);
        expect([push.mock.calls.length, inPlace.mock.calls.map((call) => new URL(String(call[2]), location.href).hash)]).toEqual([0, [`#/${SHARED}/people`]]);
        expect([asked, replaced, assigned]).toEqual([[], [], []]);
    });

    it("an account in the address is shown, and nobody is taken to the list", async () => {
        await open(`#/${SHARED}/people`, ME, false);
        expect(q("h1[data-account]")?.dataset.account).toBe(SHARED);
        expect([asked, replaced, assigned]).toEqual([[], [], []]);
    });
});
