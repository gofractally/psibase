// The app's first page put together (app.ts) with the dummy hooks, drawn in happy-dom: which view each address
// draws, that the views lead to one another by the address alone, and who the page is drawn for (nobody: nothing,
// and the sign-in round once; another account: anew, with nothing of the first one's).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { imageGuide } from "../../../../../user/CommonApi/common/packages/common-lib/src/image-guide";
import { ROBOT_PARTS } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

import type { Drawn } from "./account-image";
import { AT, type AppHooks, type Env, mountApp, viewOf } from "./app";
import type { Session } from "./hooks";
import { type Dummy, type DummyOptions, type SampleGroup, makeDummy } from "./hooks-dummy";
import { CALLED, makingsOf } from "./making";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "alice1";
const OTHER = "bob2";
const THERE = "https://invite.example/";
const GROUPS: SampleGroup[] = [
    { account: "savings22", people: [ME], needed: 1, approvers: 1 },
    { account: "team-seven", people: [ME, OTHER], needed: 2, approvers: 2 },
    { account: "bobs-shop4", people: [OTHER], needed: 1, approvers: 1 },
];
const ACCOUNT: Env["account"] = (name, tab) => `/#/${name}/${tab}`;

/** The address's fragment becomes `hash`, as a link or Back makes it so: whoever listens is told. */
const go = async (hash: string) => {
    window.location.hash = hash;
    await settle();
};

/**
 * FROM NOW ON NOBODY WHO LISTENS AFTERWARDS IS TOLD THAT THE FRAGMENT CHANGED (`hashchange` is stopped here, ahead of
 * a page mounted after this): what such a page then draws, it draws by itself. (A counter would not do: this DOM
 * says `hashchange` at `pushState` and `replaceState` too, which no browser does.)
 */
const deafen = () => {
    const silence = (event: Event) => event.stopImmediatePropagation();
    window.addEventListener("hashchange", silence);
    listening.push(() => window.removeEventListener("hashchange", silence));
};
let listening: (() => void)[] = [];

/** The address without its origin, as it is written: a fragment that is there and empty is seen (`#`). */
const address = () => window.location.href.slice(window.location.origin.length);

/** What marks each view, where it is drawn. */
const VIEWS = { list: "#list, #welcome", form: "#new-account", guide: "#guide", details: "#details", separate: "#separate" };

/**
 * `create`: how the network answers an account that is asked for (not said: as the dummy does). `starting`: while it
 * answers true the hooks do not know yet who is signed in.
 */
type Opened = { starting?: () => boolean; create?: (dummy: Dummy) => AppHooks["making"]["create"]; drawn?: Drawn | (() => Drawn); env?: Partial<Env>; /** The page is told of no change of the fragment (`deafen`). */ deaf?: boolean };

/** The page opened at `hash`. `options.user: ""`: nobody is signed in. */
const open = async (hash = "", options: DummyOptions = {}, opened: Opened = {}) => {
    await go(hash);
    const page = document.createElement("main");
    document.body.replaceChildren(page);
    const dummy = makeDummy({ user: ME, accounts: [ME, OTHER, "carol3", ...GROUPS.map((group) => group.account)], groups: GROUPS, separate: { href: THERE }, ...options });
    if (!dummy.making || !dummy.watchShared || !dummy.invites) throw new Error("the dummy makes no account, or lists none");
    if (opened.create) dummy.making.create = opened.create(dummy);
    /** Whoever the page asked to be told of the session, told `session` as the hooks tell it. */
    const heard = new Set<(session: Session) => void>();
    const { session, onSession } = dummy;
    dummy.session = () => (opened.starting?.() ? { ready: false, user: "" } : session());
    dummy.onSession = (handler) => {
        heard.add(handler);
        const stop = onSession(handler);
        return () => {
            heard.delete(handler);
            stop();
        };
    };
    const say = (told: Session) => [...heard].forEach((handler) => handler(told));
    if (opened.deaf) deafen();
    const app = mountApp(page, dummy as Dummy & AppHooks, opened.drawn ?? {}, { account: ACCOUNT, ...opened.env });
    await settle();
    const q = <T extends HTMLElement = HTMLElement>(selector: string) => page.querySelector<T>(selector);
    /** Which views are drawn (one, or none). */
    const views = () =>
        Object.entries(VIEWS)
            .filter(([, selector]) => q(selector))
            .map(([name]) => name);
    const type = (selector: string, typed: string) => {
        const input = q<HTMLInputElement>(selector)!;
        input.value = typed;
        input.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const submit = async () => {
        q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
    };
    /**
     * A press on what `selector` finds, as a pointer makes one (`how`: a modifier key held, another button). Answers
     * whether THE PAGE took the press for its own (`preventDefault`), as whoever hears the press after the page finds
     * it. The browser's own following of a link is kept out of the test: what this page leaves to the browser is left
     * undone here.
     */
    const press = (selector: string, how: MouseEventInit = {}) => {
        let taken: boolean | undefined;
        const after = (event: Event) => {
            taken = event.defaultPrevented;
            event.preventDefault();
        };
        document.addEventListener("click", after);
        q(selector)!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ...how }));
        document.removeEventListener("click", after);
        return taken;
    };
    /** The rows of the list: each account and how it stands. */
    const rows = () => [...page.querySelectorAll<HTMLElement>("#accounts [data-account]")].map((row) => `${row.dataset.account} ${row.dataset.state}`);
    const href = (selector: string) => q(selector)?.getAttribute("href");
    const signIns = () => dummy.calls.filter((call) => call === "sign-in").length;
    const owners = () => [...page.querySelectorAll<HTMLElement>("#owners [data-owner]")].map((row) => row.dataset.owner);
    return { page, dummy, app, say, q, views, type, submit, press, rows, owners, href, signIns, view: () => document.body.dataset.view };
};

let up: { stop(): void }[] = [];
const opening = async (...args: Parameters<typeof open>) => {
    const opened = await open(...args);
    up.push(opened.app);
    return opened;
};

beforeEach(async () => {
    document.body.replaceChildren();
    delete document.body.dataset.view;
    await go("");
});
afterEach(() => {
    for (const app of up) app.stop();
    up = [];
    for (const end of listening) end();
    listening = [];
    vi.restoreAllMocks();
});

describe("which view an address asks for", () => {
    it("is the list where there is no fragment, the form at #new (with the name of the refused one to edit), the cases, the long text and the second way at theirs", () => {
        expect.soft(["", "#", "#new", "#new/cafe-club6", "#how", "#details", "#separate"].map((hash) => viewOf(hash, true))).toEqual([
            { at: "list" },
            { at: "list" },
            { at: "form", edit: "" },
            { at: "form", edit: "cafe-club6" },
            { at: "guide" },
            { at: "details" },
            { at: "separate" },
        ]);
        // (The views' own addresses are those.)
        expect.soft([AT.list, AT.form, AT.edit("cafe-club6"), AT.guide, AT.details, AT.separate].map((hash) => viewOf(hash, true).at)).toEqual(["list", "form", "form", "guide", "details", "separate"]);
    });

    it("is the list for anything else: an address that is none of these, a name no account can have, and the second way where the hooks have none", () => {
        expect.soft(["#newer", "#new/", "#new/Cafe", "#new/a/b", "#how/more", "#/team-seven/people", "#invite"].map((hash) => viewOf(hash, true).at)).toEqual(Array(7).fill("list"));
        expect.soft(viewOf("#separate", false)).toEqual({ at: "list" });
    });
});

describe("the page, for whoever is signed in", () => {
    it("draws the view its address asks for, and that one alone", async () => {
        const drawn: [string, string[], string | undefined][] = [];
        for (const hash of ["", "#new", "#how", "#details", "#separate", "#nothing-of-this-page"]) {
            const page = await opening(hash);
            drawn.push([hash, page.views(), page.view()]);
        }
        expect(drawn).toEqual([
            ["", ["list"], "welcome"],
            ["#new", ["form"], "form"],
            ["#how", ["guide"], "guide"],
            ["#details", ["details"], "guide"],
            ["#separate", ["separate"], "form"],
            ["#nothing-of-this-page", ["list"], "welcome"],
        ]);
    });

    it("draws another view when the address changes, in place of the one before, and each view's links are those addresses", async () => {
        const page = await opening("");
        expect.soft([page.href("#new"), page.href("#guide-link")]).toEqual(["#new", "#how"]);
        expect.soft(page.page.dataset.at).toBe("some");
        await go("#how");
        expect.soft(page.views()).toEqual(["guide"]);
        // (What the list says of itself on the page's element is gone with it.)
        expect.soft([page.page.dataset.at, page.page.dataset.welcome]).toEqual([undefined, undefined]);
        expect.soft([page.href("#back"), page.href("#details-link"), page.href("#new")]).toEqual(["#", "#details", "#new"]);
        await go("#details");
        expect.soft(page.views()).toEqual(["details"]);
        expect.soft(page.href("#back")).toBe("#how");
        await go("#new");
        expect.soft(page.views()).toEqual(["form"]);
        expect.soft([page.href("#back"), page.href("#separate-link")]).toEqual(["#", "#separate"]);
        await go("#separate");
        expect.soft(page.views()).toEqual(["separate"]);
        expect.soft([page.href("#back"), page.href("#continue")]).toEqual(["#new", THERE]);
        // (Back, as the browser does it: the address is the one before, and so is the view.)
        await go("#new");
        expect.soft(page.views()).toEqual(["form"]);
        await go("#");
        expect.soft([page.views(), page.view()]).toEqual([["list"], "welcome"]);
    });

    it("opens each view at its top", async () => {
        const scrolled = vi.spyOn(window, "scrollTo").mockImplementation(() => {});
        await opening("");
        expect.soft(scrolled.mock.calls).toEqual([[0, 0]]);
        await go("#how");
        await go("#new");
        expect.soft(scrolled.mock.calls).toEqual([
            [0, 0],
            [0, 0],
            [0, 0],
        ]);
    });

    it("leads from a row to the account's own page, at what waits there where something does", async () => {
        const page = await opening("", { groups: [...GROUPS.slice(0, 1), { ...GROUPS[1], waiting: [{ id: 7, proposer: OTHER, reason: "", approvals: 1, needed: 2 }] }] });
        expect(["savings22", "team-seven"].map((account) => page.href(`[data-account="${account}"]`))).toEqual(["/#/savings22/people", "/#/team-seven/waiting"]);
    });

    it("has no second way where the hooks have none: no link under the form, and its address is the list's", async () => {
        const page = await opening("#new", { separate: undefined });
        expect.soft([page.views(), page.q("#separate-link")]).toEqual([["form"], null]);
        await go("#separate");
        expect.soft(page.views()).toEqual(["list"]);
    });

    it("keeps what it was asked to make from the form to the list: Create leads to the list by the address, with the account's row there as being made", async () => {
        // (A network that does not answer: the account is neither made nor refused, and nothing lists it but the page.)
        const page = await opening("#new", {}, { create: (dummy) => (draft) => (dummy.calls.push(`create ${draft.name}`), new Promise(() => {})) });
        page.type(`#${CALLED.id}`, "weekend-trip");
        await page.submit();
        expect.soft(page.dummy.calls).toEqual(["create weekend-trip"]);
        expect.soft([window.location.hash, page.views()]).toEqual(["", ["list"]]);
        expect.soft(page.rows()).toEqual(["weekend-trip making", "savings22 made", "team-seven made"]);
        // (And from the list to the form and back, it is still being made: asked of the network once.)
        await go("#new");
        await go("");
        expect.soft([page.rows()[0], page.dummy.calls.length]).toEqual(["weekend-trip making", 1]);
    });

    it("leaves the form for the list IN PLACE once an account is asked for: the address has no fragment, the list is drawn at once, no entry is added, and no change of the fragment is needed for it", async () => {
        const page = await opening("#new", {}, { deaf: true, create: (dummy) => (draft) => (dummy.calls.push(`create ${draft.name}`), new Promise(() => {})) });
        const start = address();
        expect.soft(start.endsWith("#new")).toBe(true);
        const list = start.slice(0, -"#new".length);
        const pushed = vi.spyOn(window.history, "pushState");
        page.type(`#${CALLED.id}`, "weekend-trip");
        page.q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        expect.soft([address(), page.views(), page.rows()[0]]).toEqual([list, ["list"], "weekend-trip making"]);
        await settle();
        // (The form's entry became the list's: none was added.)
        expect.soft([pushed.mock.calls.length, address(), page.views()]).toEqual([0, list, ["list"]]);
    });

    it("goes from view to view ITSELF at a press on one of its own links: the address is the view's, the view is drawn at once, an entry is added for it, and no change of the fragment is needed", async () => {
        const page = await opening("", {}, { deaf: true });
        const pushed = vi.spyOn(window.history, "pushState");
        const walked: unknown[] = [];
        // The list's one action, the form's way back, "How it works", the long text, and back from each.
        for (const link of ["#new", "#back", "#guide-link", "#details-link", "#back", "#back"]) walked.push([page.press(link), window.location.hash, address().endsWith("#"), page.views()]);
        expect.soft(walked).toEqual([
            [true, "#new", false, ["form"]],
            [true, "", true, ["list"]],
            [true, "#how", false, ["guide"]],
            [true, "#details", false, ["details"]],
            [true, "#how", false, ["guide"]],
            [true, "", true, ["list"]],
        ]);
        await settle();
        expect.soft([pushed.mock.calls.length, page.views()]).toEqual([6, ["list"]]);
    });

    it("adds no second entry for a link to the address the page is at: the view is drawn, and that is all", async () => {
        const note = () => {
            const view = document.createElement("section");
            view.id = "note";
            const self = document.createElement("a");
            self.id = "self";
            self.href = "#note";
            const on = document.createElement("a");
            on.id = "on";
            on.href = "#new";
            view.append(self, on);
            return view;
        };
        const page = await opening("#note", {}, { deaf: true, env: { other: (hash) => (hash === "#note" ? note() : null) } });
        const pushed = vi.spyOn(window.history, "pushState");
        const first = page.q("#note");
        expect.soft([page.press("#self"), window.location.hash, pushed.mock.calls.length, !!page.q("#note"), page.q("#note") === first]).toEqual([true, "#note", 0, true, false]);
        // (And a link of that view to another address is followed as any is.)
        expect.soft([page.press("#on"), window.location.hash, pushed.mock.calls.length, page.views()]).toEqual([true, "#new", 1, ["form"]]);
    });

    it("leaves a press with a modifier key or with another button to the browser, and a link that is not to one of its views", async () => {
        const page = await opening("", {}, { deaf: true });
        const pushed = vi.spyOn(window.history, "pushState");
        const left = ([{ metaKey: true }, { ctrlKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }] as MouseEventInit[]).map((how) => page.press("#new", how));
        expect.soft([left, window.location.hash, page.views(), pushed.mock.calls.length]).toEqual([[false, false, false, false, false], "", ["list"], 0]);
        // (An account's own page is another page: its row is a link the page does not follow.)
        expect.soft([page.href('[data-account="savings22"]')?.startsWith("/#/savings22/"), page.press('[data-account="savings22"]'), page.views(), pushed.mock.calls.length]).toEqual([true, false, ["list"], 0]);
        // (The same link as the first, pressed plainly: the page's.)
        expect.soft([page.press("#new"), page.views()]).toEqual([true, ["form"]]);
    });

    it("draws the view of the address Back leads to: told that the tab moved (popstate), with no change of the fragment said", async () => {
        const page = await opening("", {}, { deaf: true });
        expect.soft([page.press("#new"), page.views()]).toEqual([true, ["form"]]);
        // BACK, as a browser does it for an entry the page added itself: the address is the entry's before, and the
        // page is told that the tab moved. (Stood in for here: the address put back with no word to the page, and
        // then the browser's word.)
        const real = Object.getPrototypeOf(window.history).replaceState as History["replaceState"];
        real.call(window.history, null, "", `${window.location.pathname}${window.location.search}`);
        expect.soft(page.views()).toEqual(["form"]);
        window.dispatchEvent(new Event("popstate"));
        expect.soft([window.location.hash, page.views()]).toEqual(["", ["list"]]);
        // (Told again of the address it is drawn for: not drawn anew. What is typed stays.)
        expect.soft(page.press("#new")).toBe(true);
        page.type(`#${CALLED.id}`, "half-typed");
        window.dispatchEvent(new Event("popstate"));
        expect.soft(page.q<HTMLInputElement>(`#${CALLED.id}`)!.value).toBe("half-typed");
    });

    it("opens the form filled in with the refused one its address names, and Edit on the list leads there", async () => {
        const makings = makingsOf(() => Promise.reject(new Error("The name cafe-club6 is already taken. Choose another.")));
        makings.start({ name: "cafe-club6", people: [ME, OTHER], needed: 2 });
        const page = await opening("", {}, { env: { makings } });
        expect.soft(page.rows()[0]).toBe("cafe-club6 refused");
        expect.soft(page.href('[data-account="cafe-club6"] a')).toBe("#new/cafe-club6");
        await go("#new/cafe-club6");
        expect.soft([page.views(), page.q<HTMLInputElement>(`#${CALLED.id}`)!.value]).toEqual([["form"], "cafe-club6"]);
        expect.soft(page.owners()).toEqual([ME, OTHER]);
        // (A name that was never refused: an empty form.)
        await go("#new/never-asked");
        expect.soft(page.q<HTMLInputElement>(`#${CALLED.id}`)!.value).toBe("");
    });

    it("ends the view it leaves: going from view to view leaves nothing watching behind", async () => {
        const page = await opening("");
        const first = page.dummy.watching();
        expect.soft(first).toBeGreaterThan(0);
        for (const hash of ["#new", "#separate", "#how", "#new", ""]) await go(hash);
        expect.soft(page.dummy.watching()).toBe(first);
    });

    it("draws a view of the build's own where it has one for the address, and its own views everywhere else", async () => {
        const note = document.createElement("p");
        note.id = "elsewhere";
        const page = await opening("#/team-seven/people", {}, { env: { other: (hash) => (hash.startsWith("#/") ? note : null) } });
        expect.soft([[...page.page.children], page.views(), page.view()]).toEqual([[note], [], "other"]);
        await go("#new");
        expect.soft([page.views(), page.q("#elsewhere"), page.view()]).toEqual([["form"], null, "form"]);
        await go("");
        expect.soft(page.views()).toEqual(["list"]);
    });

    it("hands every view what accounts' images are drawn with, and what the image's guide may say", async () => {
        const shows = (page: HTMLElement) => [...page.querySelectorAll<HTMLElement>(".image-guide li[data-shows]")].map((one) => one.dataset.shows);
        // (A face is its rim alone where no robots' parts were handed over, and has its robot inside where they were:
        // more is drawn in the same places.)
        const faces = (page: HTMLElement) => [...page.querySelectorAll<HTMLElement>("[data-image-of]")].map((face) => face.innerHTML);
        for (const hash of ["", "#new", "#how"]) {
            const bare = faces((await opening(hash)).page);
            const drawn = faces((await opening(hash, {}, { drawn: { robots: ROBOT_PARTS } })).page);
            expect.soft([hash, bare.length > 0, drawn.length === bare.length, drawn.every((face, place) => face.length > bare[place].length)], `the faces at "${hash}"`).toEqual([hash, true, true, true]);
        }
        const all = imageGuide({ paid: true }).examples.map((one) => one.id);
        const free = imageGuide({ paid: false }).examples.map((one) => one.id);
        expect.soft(all.length).toBeGreaterThan(free.length);
        expect.soft(shows((await opening("#details", {}, { drawn: { paid: true } })).page)).toEqual(all);
        expect.soft(shows((await opening("#details")).page)).toEqual(free);
    });

    it("asks for what images are drawn with when a view that draws one is drawn, anew for each, and never for a page that draws nothing", async () => {
        let asked = 0;
        const drawn = () => (asked++, { robots: ROBOT_PARTS });
        const nobody = await opening("", { user: "" }, { drawn });
        expect.soft([nobody.page.childNodes.length, asked]).toEqual([0, 0]);
        const page = await opening("", {}, { drawn });
        expect.soft([page.page.querySelectorAll("[data-image-of]").length > 0, asked]).toEqual([true, 1]);
        await go("#how");
        await go("#new");
        expect.soft(asked).toBe(3);
        // (What was asked for is what the view is drawn with: the form's owner has the robot.)
        const bare = (await opening("#new")).page.querySelector('#owners [data-image-of="alice1"]')!.innerHTML;
        expect.soft(page.q('#owners [data-image-of="alice1"]')!.innerHTML.length).toBeGreaterThan(bare.length);
    });
});

describe("who the page is for", () => {
    it("draws nothing and says nothing for nobody: it starts the sign-in round, once, however often it is told that nobody is signed in", async () => {
        const page = await opening("#new", { user: "" });
        expect.soft([page.page.childNodes.length, page.page.textContent, page.view()]).toEqual([0, "", undefined]);
        expect.soft(page.dummy.calls).toEqual(["sign-in"]);
        page.dummy.become("");
        page.dummy.become("");
        await go("#how");
        await go("#new");
        expect.soft([page.page.childNodes.length, page.dummy.calls]).toEqual([0, ["sign-in"]]);
    });

    it("draws the view of its address for whoever then is signed in, where it is: the fragment is kept through the round", async () => {
        const page = await opening("#new", { user: "" });
        page.dummy.become(ME);
        await settle();
        expect.soft([window.location.hash, page.views(), page.signIns()]).toEqual(["#new", ["form"], 1]);
        expect.soft(page.owners()).toEqual([ME]);
    });

    it("draws nothing, and starts no round, until it is known who is signed in", async () => {
        let starting = true;
        const page = await opening("", {}, { starting: () => starting });
        expect.soft([page.page.childNodes.length, page.dummy.calls]).toEqual([0, []]);
        // (Told again that it is not known yet: still nothing.)
        page.say({ ready: false, user: "" });
        expect.soft([page.page.childNodes.length, page.dummy.calls]).toEqual([0, []]);
        starting = false;
        page.dummy.become(ME);
        await settle();
        expect.soft([page.views(), page.dummy.calls]).toEqual([["list"], []]);
    });

    it("starts the round for somebody who turns out to be nobody once that is known, and not before", async () => {
        let starting = true;
        const page = await opening("#how", {}, { starting: () => starting });
        expect.soft(page.dummy.calls).toEqual([]);
        starting = false;
        page.dummy.become("");
        expect.soft([page.page.childNodes.length, page.dummy.calls]).toEqual([0, ["sign-in"]]);
    });

    it("draws anew for another account, with nothing of what the first one asked to make", async () => {
        const page = await opening("", {}, { create: () => () => new Promise(() => {}) });
        await go("#new");
        page.type(`#${CALLED.id}`, "weekend-trip");
        await page.submit();
        expect.soft(page.rows()).toEqual(["weekend-trip making", "savings22 made", "team-seven made"]);
        page.dummy.become(OTHER);
        await settle();
        expect.soft(page.rows()).toEqual(["team-seven made", "bobs-shop4 made"]);
        expect.soft(page.signIns()).toBe(0);
        // (The form is the new account's too: its first owner is whoever is there now.)
        await go("#new");
        expect.soft(page.owners()).toEqual([OTHER]);
        page.dummy.become(ME);
        await settle();
        expect.soft(page.owners()).toEqual([ME]);
        await go("");
        expect.soft(page.rows()).toEqual(["savings22 made", "team-seven made"]);
    });

    it("is not drawn anew when it is told again of the account it is drawn for: what the person typed stays where it is", async () => {
        const page = await opening("#new");
        const field = page.q<HTMLInputElement>(`#${CALLED.id}`)!;
        page.type(`#${CALLED.id}`, "weekend-trip");
        page.say({ ready: true, user: ME });
        // (Not known for a moment, as while what answers the page starts again: nothing is taken away.)
        page.say({ ready: false, user: "" });
        await settle();
        expect.soft([page.q(`#${CALLED.id}`) === field, field.value, page.signIns()]).toEqual([true, "weekend-trip", 0]);
    });

    it("takes away what was drawn when the person signs out while it is up, and starts no round for that", async () => {
        const page = await opening("#new");
        expect.soft(page.views()).toEqual(["form"]);
        page.dummy.become("");
        await settle();
        expect.soft([page.page.childNodes.length, page.view(), page.dummy.watching(), page.signIns()]).toEqual([0, undefined, 0, 0]);
        // (Somebody again: the view of the address, for them.)
        page.dummy.become(OTHER);
        await settle();
        expect.soft([page.views(), page.signIns()]).toEqual([["form"], 0]);
    });

    it("stops: no address and no session draws anything after, and nothing is left watching", async () => {
        const page = await open("");
        page.app.stop();
        const drawn = page.page.innerHTML;
        await go("#how");
        page.dummy.become(OTHER);
        page.dummy.become("");
        await settle();
        expect.soft([page.page.innerHTML === drawn, page.dummy.watching(), page.dummy.calls]).toEqual([true, 0, []]);
    });
});
