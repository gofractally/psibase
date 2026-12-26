// The app's first page with the dummy hooks, drawn in happy-dom: the welcome, "Your accounts" and its rows (made,
// being made, refused), "How it works" (its cases, each the list's own row) and the long text behind it, that every
// account and person drawn has its face (the image every page draws for that account), and that
// nothing drawn says what an account is made of, or says anything in words a person does not have (welcome.ts).
import { beforeEach, describe, expect, it } from "vitest";

import { GUIDE_PICTURE, type GuideExample, type GuideImage, IMAGE_GUIDE, ROBOT_CREDIT, robotCredit } from "../../../../../user/CommonApi/common/packages/common-lib/src/image-guide";
import { personCoin } from "../../../../../user/CommonApi/common/packages/common-lib/src/person-coin";
import { ROBOT_PARTS, type RobotParts } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

import { type Drawn, IMAGE_GUIDE_AT } from "./account-image";
import type { Group, Live } from "./hooks";
import { type DummyOptions, type SampleGroup, makeDummy } from "./hooks-dummy";
import { makingsOf } from "./making";
import { notAPersonsWord, wordsDrawn } from "./plain-words";
import { type Ways, type WelcomeHooks, details, guide, mount } from "./welcome";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "alice1";
const WAYS: Ways = { making: "#new", edit: (name) => `#new/${name}`, guide: "#how", account: (name, tab) => `#/${name}/${tab}` };
/** Where "How it works" leads: back to the list, to the making form, and on to the long text. */
const GUIDE_WAYS = { back: "#", making: "#new", details: "#details" };
const alone = (account: string, kind?: Group["kind"]): SampleGroup => ({ account, kind, people: [ME], needed: 1, approvers: 1 });
const TEAM: SampleGroup = { account: "team7", kind: "shared", people: [ME, "bob2", "carol3"], needed: 2, approvers: 3, waiting: [{ id: 7, proposer: "bob2", reason: "", approvals: 1, needed: 2 }] };

const open = async (options: DummyOptions = {}, wrap: (hooks: WelcomeHooks) => WelcomeHooks = (hooks) => hooks, drawn?: Drawn) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy({ user: ME, accounts: [ME, "bob2", "carol3"], ...options });
    if (!hooks.making || !hooks.watchShared || !hooks.invites) throw new Error("the dummy lists no accounts, or makes none");
    const makings = makingsOf(hooks.making.create);
    const mounted = mount(root, wrap(hooks as typeof hooks & WelcomeHooks), WAYS, makings, drawn);
    await settle();
    const q = <T extends HTMLElement = HTMLElement>(selector: string) => root.querySelector<T>(selector);
    const row = (account: string) => q(`#accounts [data-account="${account}"]`);
    const rows = () => [...root.querySelectorAll<HTMLElement>("#accounts [data-account]")].map((one) => `${one.dataset.account} ${one.dataset.state}`);
    return { root, hooks, makings, mounted, q, row, rows };
};

beforeEach(() => document.body.replaceChildren());

describe("with no account yet", () => {
    it("the welcome is the page: the plain case first, one action, and no list", async () => {
        const page = await open();
        expect.soft(page.root.dataset.at).toBe("none");
        expect.soft(page.q("#list")).toBeNull();
        expect.soft(page.q("#welcome h1")!.textContent).toBe("More accounts");
        expect.soft([...page.root.querySelectorAll<HTMLElement>("[data-point]")].map((point) => point.dataset.point)).toEqual(["own", "others", "act", "fuel"]);
        expect.soft([...page.root.querySelectorAll(".primary")].map((one) => [one.textContent, one.getAttribute("href")])).toEqual([["New account", "#new"]]);
    });

    it("an “i” opens its own sentences, and closes them", async () => {
        const page = await open();
        expect.soft(page.q(".more")).toBeNull();
        page.q("#info-own")!.click();
        expect.soft([...page.root.querySelectorAll(".more")].map((one) => one.id)).toEqual(["more-own"]);
        expect.soft(page.q("#more-own")!.textContent).toBe("A second name with its own tokens and apps. Only you run it.");
        page.q("#info-own")!.click();
        expect.soft(page.q(".more")).toBeNull();
    });
});

describe("your accounts", () => {
    it("an account only the person runs reads “Only you”: no number of approvals, no word of approving, nobody's face", async () => {
        const page = await open({ groups: [alone("savings2")] });
        expect.soft(page.q("#list-title")!.textContent).toBe("Your accounts");
        const row = page.row("savings2")!;
        expect.soft(row.textContent).toBe("@savings2Only you");
        expect.soft(row.querySelector("[data-runs]")!.getAttribute("data-runs")).toBe("you");
        expect.soft(row.querySelectorAll("[data-face], .faces, .wait").length).toBe(0);
        expect.soft(row.getAttribute("href")).toBe("#/savings2/people");
    });

    it("one run with others reads N of M, and what waits for this person's own press", async () => {
        const page = await open({ groups: [TEAM] });
        const row = page.row("team7")!;
        expect.soft(row.querySelector("[data-runs]")!.textContent).toBe("2 of 3 must approve");
        expect.soft([...row.querySelectorAll(".wait")].map((one) => one.textContent)).toEqual(["1 to approve"]);
        expect.soft(row.getAttribute("href")).toBe("#/team7/waiting");
    });

    it("are in the order handed over, the person's own among the others", async () => {
        const page = await open({ groups: [alone("savings2"), TEAM, alone("shop4")] });
        expect.soft(page.rows()).toEqual(["savings2 made", "team7 made", "shop4 made"]);
    });

    it("draw the same whichever kind an account is underneath: nothing on the page says which", async () => {
        const drawn = async (...kinds: Group["kind"][]) => (await open({ groups: [alone("savings2", kinds[0]), TEAM, alone("shop4", kinds[1])] })).root.innerHTML;
        const one = await drawn("one-owner", "shared");
        expect.soft(await drawn("shared", "one-owner")).toBe(one);
        expect.soft(await drawn("shared", "shared")).toBe(one);
        expect.soft(await drawn("one-owner", "one-owner")).toBe(one);
        expect.soft(await drawn(undefined, undefined)).toBe(one);
        // (And what is drawn is the account one person runs, twice: so the comparison is of something.)
        expect.soft((one.match(/Only you/g) ?? []).length).toBe(2);
    });
});

describe("an invitation", () => {
    it("says N of M where several run the account, and no number where one person does", async () => {
        const page = await open({
            groups: [
                { account: "bakery5", people: ["bob2", "carol3"], invited: [ME], needed: 2, approvers: 2 },
                { account: "solo-shop3", people: ["bob2"], invited: [ME], needed: 1, approvers: 1 },
            ],
        });
        const invite = (account: string) => page.q(`[data-invite="${account}"]`)!;
        expect.soft(invite("bakery5").querySelector("[data-runs]")!.textContent).toBe("2 of 2 must approve");
        expect.soft(invite("solo-shop3").querySelector("[data-runs]")).toBeNull();
        expect.soft(invite("solo-shop3").textContent).not.toMatch(/\d of \d|approve/i);
        expect.soft(invite("solo-shop3").querySelector("small")!.textContent).toBe("Invited by @bob2");
        // (Invited, and with no account yet: the welcome is whole, and there is no list.)
        expect.soft([page.q("#list"), page.q("#welcome")!.className]).toEqual([null, "card welcome"]);
    });
});

describe("an account that is being made", () => {
    it("is a row at once, first in the list, with its own bar, and leads nowhere until it is made; New account stays", async () => {
        const page = await open({ hold: true, groups: [alone("savings2")] });
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        expect.soft(page.rows()).toEqual(["trip-fund8 making", "savings2 made"]);
        const row = page.row("trip-fund8")!;
        expect.soft(row.tagName).toBe("DIV");
        expect.soft(row.querySelector("[data-runs]")!.textContent).toBe("Only you");
        expect.soft(row.closest("li")!.querySelector('[role="progressbar"]')!.getAttribute("aria-label")).toBe("Creating @trip-fund8");
        expect.soft(page.q("#new")!.getAttribute("href")).toBe("#new");
        // A second, while the first is on its way: each row has its own bar.
        page.makings.start({ name: "our-team12", people: [ME, "bob2", "carol3"], needed: 2 });
        expect.soft(page.rows()).toEqual(["trip-fund8 making", "our-team12 making", "savings2 made"]);
        expect.soft(page.row("our-team12")!.querySelector("[data-runs]")!.textContent).toBe("You · 2 invited");
        expect.soft(page.root.querySelectorAll('#accounts [role="progressbar"]').length).toBe(2);
        // The network has the first: it is a row that leads to the account, and has no bar; the second is as it was.
        page.hooks.confirm();
        await settle();
        expect.soft(page.rows()).toEqual(["our-team12 making", "savings2 made", "trip-fund8 made"]);
        expect.soft([page.row("trip-fund8")!.tagName, page.row("trip-fund8")!.getAttribute("href")]).toEqual(["A", "#/trip-fund8/people"]);
        expect.soft([...page.root.querySelectorAll('#accounts [role="progressbar"]')].map((bar) => bar.getAttribute("aria-label"))).toEqual(["Creating @our-team12"]);
        expect.soft(page.root.querySelectorAll(".primary").length).toBe(1);
    });

    it("is the page's row where no account was there before: the welcome gives way to the list", async () => {
        const page = await open({ hold: true });
        expect.soft(page.root.dataset.at).toBe("none");
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        expect.soft(page.root.dataset.at).toBe("some");
        expect.soft(page.rows()).toEqual(["trip-fund8 making"]);
        expect.soft(page.q("#welcome")!.className).toBe("strip");
    });
});

describe("an account the network refused", () => {
    it("says so in its own place, with why and with what the person can do, and is never drawn as made", async () => {
        const page = await open({ hold: true, groups: [alone("savings2")] });
        page.makings.start({ name: "cafe-club6", people: [ME], needed: 1 });
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        page.hooks.refuse("chain: The name cafe-club6 is already taken. Choose another.");
        await settle();
        expect.soft(page.rows()).toEqual(["cafe-club6 refused", "trip-fund8 making", "savings2 made"]);
        const row = page.row("cafe-club6")!;
        expect.soft(row.tagName).toBe("DIV");
        expect.soft(row.querySelector(".chip")!.textContent).toBe("Not created");
        expect.soft(row.querySelector(".why")!.textContent).toBe("The name cafe-club6 is already taken. Choose another.");
        expect.soft(row.closest("li")!.querySelector('[role="progressbar"]')).toBeNull();
        expect.soft(row.querySelector("[data-runs]")).toBeNull();
        expect.soft([...row.querySelectorAll(".fix > *")].map((one) => [one.tagName, one.textContent, one.getAttribute("href")])).toEqual([
            ["A", "Edit", "#new/cafe-club6"],
            ["BUTTON", "Remove", null],
        ]);
        // Remove takes it off the list, and nothing else.
        row.querySelector<HTMLButtonElement>(".fix button")!.click();
        expect.soft(page.rows()).toEqual(["trip-fund8 making", "savings2 made"]);
    });
});

describe("where the list could not be read", () => {
    /** Hooks whose list cannot be read the first time it is opened, and can from then on. */
    const failing = (hooks: WelcomeHooks): WelcomeHooks => {
        let opened = 0;
        return {
            ...hooks,
            watchShared: (onItem: (item: Live<Group[]>) => void) => {
                if (opened++) return hooks.watchShared(onItem);
                onItem({ pending: false, followed: false, error: "The network did not answer." });
                return () => {};
            },
        };
    };

    it("says Not available, with Refresh, and is never drawn as none; Refresh reads it", async () => {
        const page = await open({ groups: [alone("savings2")] }, failing);
        expect.soft(page.root.dataset.at).toBe("unread");
        expect.soft(page.q("#unread")!.textContent).toBe("Not availableRefresh");
        expect.soft(page.q("#welcome")!.className).toBe("strip");
        expect.soft(page.q("#accounts")).toBeNull();
        page.q<HTMLButtonElement>("#unread button")!.click();
        await settle();
        expect.soft(page.rows()).toEqual(["savings2 made"]);
        expect.soft(page.q("#unread")).toBeNull();
    });

    it("an account that is being made is a row all the same", async () => {
        const page = await open({ hold: true }, failing);
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        expect.soft(page.root.dataset.at).toBe("unread");
        expect.soft(page.rows()).toEqual(["trip-fund8 making"]);
        expect.soft(page.q("#unread")).not.toBeNull();
    });
});

describe("the words", () => {
    /** Every "i" in sight opened, one after another (each redraws the page). */
    const openAll = (root: HTMLElement) => {
        for (let closed; (closed = root.querySelector<HTMLElement>('.info[aria-expanded="false"]')); ) closed.click();
    };

    it("that a person does not have are found however they are written, and a person's own words are let through", () => {
        const found = ["sent at your own press", "One press is enough", "what you do as it is sent", "whose one member alone satisfies it", "the form underneath", "the turn between the two forms", "a stand-in for the rule", "1 of 1", "the plugin", "on any chain"].map(notAPersonsWord);
        expect.soft(found).toEqual(["sent", "press", "sent", "member", "form", "forms", "stand-in", "1 of 1", "plugin", "chain"]);
        expect.soft(["1 to send", "It sends what it must", "Only you", "express", "Approvals needed", "2 of 3", "You act for it by yourself; nobody else has to approve."].map(notAPersonsWord)).toEqual(["", "", "", "", "", "", ""]);
    });

    it("are read piece by piece, with what a control is called and the example a field shows: two pieces never read as one word", () => {
        const drawn = document.createElement("div");
        drawn.innerHTML = '<p><span>Not sent</span><span>The name</span> <b> 1 </b>of<b>1</b></p><button aria-label="Press here" title="A tip"><svg><title>x</title></svg></button><input placeholder="the form"><style>.sent {}</style><script>press()</script>';
        expect.soft(wordsDrawn(drawn)).toBe("Not sent\nThe name\n1\nof\n1\nPress here\nA tip\nx\nthe form");
        expect.soft(notAPersonsWord(wordsDrawn(drawn))).toBe("sent");
        expect.soft(notAPersonsWord("1\nof\n1")).toBe("1\nof\n1");
    });

    it("are a person's own on every view: none of the words the people who build it use among themselves", async () => {
        const none = await open();
        openAll(none.root);
        expect.soft(none.root.querySelectorAll(".more").length).toBe(4);
        expect.soft(notAPersonsWord(wordsDrawn(none.root))).toBe("");
        // The list, with an invitation, something waiting, one being made and one refused, and the strip's points open.
        const some = await open({ hold: true, groups: [alone("savings2"), TEAM, { account: "bakery5", people: ["bob2", "carol3"], invited: [ME], needed: 2, approvers: 2 }] });
        some.makings.start({ name: "cafe-club6", people: [ME], needed: 1 });
        some.makings.start({ name: "trip-fund8", people: [ME, "bob2"], needed: 2 });
        some.hooks.refuse("chain: The name cafe-club6 is already taken. Choose another.");
        await settle();
        openAll(some.root);
        expect.soft(some.rows()).toEqual(["cafe-club6 refused", "trip-fund8 making", "savings2 made", "team7 made"]);
        expect.soft(notAPersonsWord(wordsDrawn(some.root))).toBe("");
        // "How it works" (what each "i" would open is read too, open or not), and the long text behind it.
        const cases = guide(GUIDE_WAYS);
        expect.soft(cases.querySelectorAll("[data-case] .more").length).toBe(5);
        expect.soft(notAPersonsWord(wordsDrawn(cases))).toBe("");
        // (The long text as it is where a picture of one's own can be paid for: with every example of the image's guide.)
        const long = details({ back: "#how" }, { paid: true });
        expect.soft(long.querySelectorAll("[data-section]").length).toBeGreaterThan(3);
        expect.soft(long.querySelectorAll("[data-shows]").length).toBe(IMAGE_GUIDE.examples.length);
        expect.soft(notAPersonsWord(wordsDrawn(long))).toBe("");
    });
});

describe("how it works", () => {
    const cards = (page: HTMLElement) => [...page.querySelectorAll<HTMLElement>("[data-case]")];
    /** What a row says: the account, who runs it, what waits there. (Of the case that is no row of the list: the account, and what it has in place of owners.) */
    const said = (card: Element) => {
        const row = card.querySelector(".accounts.example [data-account]");
        const apart = card.querySelector("[data-apart]");
        if (!row) return [apart?.getAttribute("data-apart"), apart?.querySelector(".chip")?.textContent ?? "", ""];
        return [row.getAttribute("data-account"), row.querySelector("[data-runs]")?.textContent ?? "", [...row.querySelectorAll(".wait")].map((one) => one.textContent).join(", ")];
    };
    /** How many sentences. */
    const sentences = (text: string) => text.split(/(?<=[.!?])\s+/).filter(Boolean).length;

    it("is a few cases a person recognises, each a card: a drawing and a colour of its own, a title, the thing itself as a row, its owners' faces, and one line", () => {
        const page = guide(GUIDE_WAYS);
        const drawn = cards(page).map((card) => [
            card.dataset.case,
            card.querySelector("h2")!.textContent,
            ...said(card),
            [...card.querySelectorAll("[data-face] .account-name")].map((face) => face.textContent).join(" "),
            card.querySelector(".case-line")!.textContent,
        ]);
        expect.soft(drawn).toEqual([
            ["own", "Savings of your own", "savings2", "Only you", "", "", "You act for it by yourself."],
            ["either", "A two-partner shop", "corner-shop4", "1 of 2 must approve", "", "@ann3 @ben5", "Either partner can act alone."],
            ["club", "A club's money", "chess-club7", "2 of 3 must approve", "", "@ann3 @ben5 @cleo8", "Nothing moves until 2 of the 3 agree."],
            ["waits", "Waiting for approvals", "chess-club7", "2 of 3 must approve", "1 to approve", "", "It waits, and the other owners see it on their list."],
            ["apart", "A separate account", "trips9", "Own passkey", "", "", "It signs in by itself."],
        ]);
        // (A colour says nothing alone: every card has its drawing and its words. No two cards share a drawing or a colour.)
        const drawings = cards(page).map((card) => card.querySelector(".case-head path")?.getAttribute("d") ?? "");
        expect.soft(drawings.every(Boolean) && new Set(drawings).size).toBe(5);
        expect.soft(cards(page).map((card) => card.className)).toEqual(["case blue", "case green", "case amber", "case violet", "case rose"]);
    });

    it("draws the account that is not the person's to act for as no row of their list: a box of its own, a face, a handle, and that it has its own passkey", () => {
        const page = guide(GUIDE_WAYS);
        const card = page.querySelector<HTMLElement>('[data-case="apart"]')!;
        // (Nothing of the list's: no list box, no row, nobody's faces under it.)
        expect.soft(card.querySelectorAll(".accounts, .account-row, [data-account], .faces, [data-runs]").length).toBe(0);
        const box = card.querySelector<HTMLElement>("[data-apart]")!;
        expect.soft([box.tagName, box.className, [...box.children].map((part) => part.className)]).toEqual(["DIV", "apart-row", ["avatar large image", "name", "chip count"]]);
        expect.soft([box.querySelector<HTMLElement>(".avatar")!.dataset.imageOf, box.querySelector(".account-name")!.textContent]).toEqual(["trips9", "@trips9"]);
        // (The key is drawn beside the words: the same drawing as the card's own.)
        expect.soft(box.querySelector(".chip path")!.getAttribute("d")).toBe(card.querySelector(".case-head path")!.getAttribute("d"));
        // (And the four that are rows of the list have no such box.)
        expect.soft(page.querySelectorAll("[data-apart]").length).toBe(1);
    });

    it("shows each case as the list's own row: the same parts with the same words in the same order, less the arrow that leads on", async () => {
        const shared = (account: string, people: string[], needed: number, waiting: SampleGroup["waiting"] = []): SampleGroup => ({ account, kind: "shared", people, needed, approvers: people.length, waiting });
        const club = [ME, "ben5", "cleo8"];
        const list = await open({ accounts: club, groups: [alone("savings2"), shared("corner-shop4", [ME, "ben5"], 1), shared("chess-club7", club, 2)] });
        const waiting = await open({ accounts: club, groups: [shared("chess-club7", club, 2, [{ id: 7, proposer: "ben5", reason: "", approvals: 1, needed: 2 }])] });
        const page = guide(GUIDE_WAYS);
        /** A row's parts as they are drawn, after whether it has a second line. */
        const parts = (row: Element) => [row.className, ...[...row.children].map((part) => part.outerHTML)];
        for (const [id, from, account] of [["own", list, "savings2"], ["either", list, "corner-shop4"], ["club", list, "chess-club7"], ["waits", waiting, "chess-club7"]] as const) {
            const real = parts(from.row(account)!);
            expect.soft(real.pop(), `${id}: the list's row ends with its arrow`).toContain("chevron");
            expect.soft(parts(page.querySelector(`[data-case="${id}"] .accounts.example [data-account]`)!), id).toEqual(real);
        }
        // (And the box a row stands in is the list's own.)
        expect.soft([list.q("#accounts")!.tagName, list.q("#accounts")!.className]).toEqual(["UL", "accounts"]);
        expect.soft(cards(page).map((card) => card.querySelector("ul")?.className ?? "none")).toEqual([...Array(4).fill("accounts example"), "none"]);
    });

    it("an “i” on a card opens that card's own sentences, two at the most, and no other's; and closes them", () => {
        const page = guide(GUIDE_WAYS);
        const opened = () => cards(page).flatMap((card) => (card.querySelector<HTMLElement>(".more")!.hidden ? [] : [card.dataset.case]));
        const told = () => cards(page).map((card) => card.querySelector(".info")!.getAttribute("aria-expanded"));
        expect.soft(opened()).toEqual([]);
        expect.soft(cards(page).map((card) => sentences(card.querySelector(".more")!.textContent ?? "") <= 2)).toEqual([true, true, true, true, true]);
        page.querySelector<HTMLElement>("#info-case-club")!.click();
        expect.soft(opened()).toEqual(["club"]);
        expect.soft(told()).toEqual(["false", "false", "true", "false", "false"]);
        expect.soft([page.querySelector("#info-case-club")!.getAttribute("aria-controls"), page.querySelector("#more-case-club")!.textContent]).toEqual(["more-case-club", "Each owner approves or rejects what the club is about to do."]);
        page.querySelector<HTMLElement>("#info-case-club")!.click();
        expect.soft(opened()).toEqual([]);
        expect.soft(told()).toEqual(["false", "false", "false", "false", "false"]);
    });

    it("has no running text: a card says one line, the long text is one link away, and the one action is last", () => {
        const page = guide(GUIDE_WAYS);
        const shown = [...page.querySelectorAll<HTMLElement>("p")].filter((one) => !one.hidden);
        expect.soft(shown.map((one) => [one.className, sentences(one.textContent ?? "")])).toEqual(Array(5).fill(["case-line", 1]));
        // (Whatever is a sentence on the page is a card's one line, or what its "i" opens: five of each.)
        expect.soft(wordsDrawn(page).split("\n").filter((piece) => /[.!?]$/.test(piece)).length).toBe(10);
        expect.soft(page.querySelectorAll("dl, [data-section]").length).toBe(0);
        expect.soft([...page.children].map((part) => part.id || part.tagName)).toEqual(["back", "H1", "cases", "details-link", "new"]);
        expect.soft([page.querySelector("#details-link")!.textContent, page.querySelector("#details-link")!.getAttribute("href")]).toEqual(["All the details", "#details"]);
        expect.soft([...page.querySelectorAll(".primary")].map((one) => [one.textContent, one.getAttribute("href")])).toEqual([["New account", "#new"]]);
        expect.soft([page.querySelector("#back")!.textContent, page.querySelector("#back")!.getAttribute("href")]).toEqual(["‹ Your accounts", "#"]);
    });

    it("keeps the long text one link further: every section of it, and the way back to the cases", () => {
        const page = details({ back: "#how" });
        expect.soft([...page.querySelectorAll<HTMLElement>("[data-section]")].map((one) => one.dataset.section)).toEqual(["own", "what", "making", "invitations", "levels", "proposals", "acting", "paying", "changes", "seen", "limits", "image"]);
        expect.soft(page.querySelector("h1")!.textContent).toBe("All the details");
        expect.soft(page.querySelector('[data-section="own"] p')!.textContent).toContain("You act for it by yourself; nobody else has to approve.");
        expect.soft([page.querySelector("#back")!.textContent, page.querySelector("#back")!.getAttribute("href")]).toEqual(["‹ How it works", "#how"]);
        expect.soft(page.querySelectorAll(".primary").length).toBe(0);
    });
});

describe("an account's face", () => {
    /** Markup as an element holds it once it is placed there. */
    const drawnAs = (markup: string) => {
        const place = document.createElement("span");
        place.innerHTML = markup;
        return place.innerHTML;
    };
    /** The image the library draws for `account` at `size`: with the robots' parts, or its rim alone. */
    const image = (account: string, size: number, robots?: RobotParts) => drawnAs(personCoin(account, { size, robots }).svg);
    /** The faces under `root` (or what else is asked for there). */
    const faces = (root: ParentNode, selector = ".avatar") => [...root.querySelectorAll<HTMLElement>(selector)];
    const invited: SampleGroup = { account: "bakery5", people: ["bob2", "carol3"], invited: [ME], needed: 2, approvers: 2 };

    it("in each row of the list is the image every page draws for that account, at the row's size: no letter, and nothing said to somebody who hears the page", async () => {
        const page = await open({ groups: [alone("savings2"), TEAM] }, undefined, { robots: ROBOT_PARTS });
        for (const account of ["savings2", "team7"]) {
            const row = page.row(account)!;
            expect.soft(faces(row).length, account).toBe(1);
            const face = row.firstElementChild as HTMLElement;
            expect.soft(face.innerHTML, account).toBe(image(account, 44, ROBOT_PARTS));
            expect.soft([face.className, face.textContent, face.getAttribute("aria-hidden")], account).toEqual(["avatar large image", "", "true"]);
        }
        // (Two accounts, two images; and an image with the parts has a robot in it.)
        expect.soft(image("savings2", 44, ROBOT_PARTS)).not.toBe(image("team7", 44, ROBOT_PARTS));
        expect.soft(image("savings2", 44, ROBOT_PARTS)).toContain("<g transform=");
    });

    it("without the robots' parts is the account's rim alone, and no letter", async () => {
        const page = await open({ groups: [alone("savings2")] });
        const face = page.row("savings2")!.querySelector<HTMLElement>(".avatar")!;
        expect.soft(face.innerHTML).toBe(image("savings2", 44));
        expect.soft([face.innerHTML.includes("<g transform="), face.textContent]).toEqual([false, ""]);
    });

    it("of an account that is being made, and of one the network refused, is that account's too", async () => {
        const page = await open({ hold: true, groups: [alone("savings2")] }, undefined, { robots: ROBOT_PARTS });
        page.makings.start({ name: "cafe-club6", people: [ME], needed: 1 });
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        page.hooks.refuse("chain: The name cafe-club6 is already taken. Choose another.");
        await settle();
        expect.soft(page.rows()).toEqual(["cafe-club6 refused", "trip-fund8 making", "savings2 made"]);
        for (const account of ["cafe-club6", "trip-fund8"]) expect.soft(faces(page.row(account)!).map((face) => face.innerHTML), account).toEqual([image(account, 44, ROBOT_PARTS)]);
    });

    it("in an invitation: the account's at the row's size, and each of its people's small beside their handle", async () => {
        const page = await open({ groups: [invited] }, undefined, { robots: ROBOT_PARTS });
        const invite = page.q('[data-invite="bakery5"]')!;
        expect.soft((invite.querySelector(".invite-row")!.firstElementChild as HTMLElement).innerHTML).toBe(image("bakery5", 44, ROBOT_PARTS));
        expect.soft(faces(invite, "[data-face]").map((one) => [one.dataset.face, one.firstElementChild!.className, one.firstElementChild!.innerHTML, one.textContent])).toEqual([
            ["bob2", "avatar image", image("bob2", 22, ROBOT_PARTS), "@bob2"],
            ["carol3", "avatar image", image("carol3", 22, ROBOT_PARTS), "@carol3"],
        ]);
        // (All of the invitation's faces: the account's and its two people's.)
        expect.soft(faces(invite).length).toBe(3);
    });

    it("is drawn as its rim at once where the robots' parts are only promised, and with its robot once they are here: in place, the rows are not drawn anew", async () => {
        let arrive: (parts: RobotParts) => void = () => {};
        const page = await open({ groups: [alone("savings2"), invited] }, undefined, { robots: new Promise<RobotParts>((kept) => (arrive = kept)) });
        const row = page.row("savings2")!;
        const person = page.q('[data-face="bob2"] .avatar')!;
        expect.soft([row.querySelector(".avatar")!.innerHTML, person.innerHTML]).toEqual([image("savings2", 44), image("bob2", 22)]);
        row.focus();
        arrive(ROBOT_PARTS);
        await settle();
        expect.soft([row.querySelector(".avatar")!.innerHTML, person.innerHTML]).toEqual([image("savings2", 44, ROBOT_PARTS), image("bob2", 22, ROBOT_PARTS)]);
        // (The same row and the same face as before, still on the page; and the person is where they were.)
        expect.soft([page.row("savings2") === row, person.isConnected, document.activeElement === row]).toEqual([true, true, true]);
        // What is drawn after they arrived has its robot from the start.
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        expect.soft(page.row("trip-fund8")!.querySelector(".avatar")!.innerHTML).toBe(image("trip-fund8", 44, ROBOT_PARTS));
    });

    it("stays its rim where the robots' parts could not be fetched: nothing is said, and nothing is thrown", async () => {
        // (What nobody took of a promise that failed is told to the process: heard here.)
        const thrown: string[] = [];
        const heard = (reason: unknown) => void thrown.push(String(reason));
        process.on("unhandledRejection", heard);
        const page = await open({ groups: [alone("savings2")] }, undefined, { robots: Promise.reject(new Error("no parts")) });
        const cards = guide(GUIDE_WAYS, { robots: Promise.reject(new Error("no parts")) });
        await settle();
        process.off("unhandledRejection", heard);
        expect.soft(thrown).toEqual([]);
        expect.soft([page.row("savings2")!.querySelector(".avatar")!.innerHTML, cards.querySelector('[data-case="own"] .avatar')!.innerHTML]).toEqual([image("savings2", 44), image("savings2", 44)]);
        expect.soft(`${page.root.textContent} ${cards.textContent}`).not.toMatch(/no parts|robot/i);
    });

    it("is not drawn on a page that was taken away, when the parts arrive late", async () => {
        let arrive: (parts: RobotParts) => void = () => {};
        const page = await open({ groups: [alone("savings2")] }, undefined, { robots: new Promise<RobotParts>((kept) => (arrive = kept)) });
        page.mounted.stop();
        const before = page.root.innerHTML;
        arrive(ROBOT_PARTS);
        await settle();
        expect.soft(page.root.innerHTML).toBe(before);
    });

    it("in “How it works”: the account of each card's row and of the account apart at the row's size, and each owner's small; a card's own drawing stays", async () => {
        const page = guide(GUIDE_WAYS, { robots: ROBOT_PARTS });
        const card = (id: string) => page.querySelector<HTMLElement>(`[data-case="${id}"]`)!;
        expect.soft((card("own").querySelector("[data-account]")!.firstElementChild as HTMLElement).innerHTML).toBe(image("savings2", 44, ROBOT_PARTS));
        expect.soft((card("apart").querySelector("[data-apart]")!.firstElementChild as HTMLElement).innerHTML).toBe(image("trips9", 44, ROBOT_PARTS));
        expect.soft(faces(card("club"), "[data-face]").map((one) => [one.dataset.face, one.firstElementChild!.innerHTML])).toEqual(["ann3", "ben5", "cleo8"].map((person) => [person, image(person, 22, ROBOT_PARTS)]));
        // (Each card: its row's or its box's one face, and one for each owner drawn under it.)
        expect.soft([...page.querySelectorAll<HTMLElement>("[data-case]")].map((one) => [one.dataset.case, faces(one).length])).toEqual([["own", 1], ["either", 3], ["club", 4], ["waits", 1], ["apart", 1]]);
        // (The card's own drawing is the card's, not an account's image.)
        expect.soft([...page.querySelectorAll(".case-head")].every((head) => head.querySelector(".case-icon") && !head.querySelector(".avatar"))).toBe(true);
        // Promised: the rims at once, the robots when the parts are here, in the same places.
        let arrive: (parts: RobotParts) => void = () => {};
        const later = guide(GUIDE_WAYS, { robots: new Promise<RobotParts>((kept) => (arrive = kept)) });
        const face = later.querySelector<HTMLElement>('[data-case="own"] .avatar')!;
        expect.soft(face.innerHTML).toBe(image("savings2", 44));
        arrive(ROBOT_PARTS);
        await settle();
        expect.soft([face.innerHTML, later.contains(face)]).toEqual([image("savings2", 44, ROBOT_PARTS), true]);
    });
});

describe("the guide of an account's image, in the long text", () => {
    const drawnAs = (markup: string) => {
        const place = document.createElement("span");
        place.innerHTML = markup;
        return place.innerHTML;
    };
    /** An example's image as the library draws it at the guide's size. */
    const shown = (image: GuideImage, robots?: RobotParts) => drawnAs(personCoin(image.account, { size: IMAGE_GUIDE_AT.size, picture: image.picture ? GUIDE_PICTURE : undefined, rim: image.rim, robots }).svg);
    const section = (page: HTMLElement) => page.querySelector<HTMLElement>('[data-section="image"]')!;
    /** The section's examples as they are drawn: which, its one line, the names under its images, and its images. */
    const rows = (page: HTMLElement) =>
        [...section(page).querySelectorAll<HTMLElement>("[data-shows]")].map((row) => [row.dataset.shows, row.querySelector("p")?.textContent, [...row.querySelectorAll(".called")].map((called) => called.textContent), [...row.querySelectorAll(".guide-image")].map((image) => image.innerHTML)]);
    const as = (examples: readonly GuideExample[], robots?: RobotParts) => examples.map((one) => [one.id, one.line, one.images.flatMap((image) => (image.called ? [image.called] : [])), one.images.map((image) => shown(image, robots))]);
    /** The library's examples that need nothing of a network. */
    const free = IMAGE_GUIDE.examples.filter((one) => one.needs === undefined);

    it("is the long text's last section: the guide's question as its title, where a picture of one's own can be paid for every example of the library's, and last the credit for the robots' drawings with the licence's own page", () => {
        const page = details({ back: "#how" }, { robots: ROBOT_PARTS, paid: true });
        const part = section(page);
        expect.soft(page.lastElementChild).toBe(part);
        expect.soft([...part.children].map((one) => one.tagName)).toEqual(["H2", "UL", "P"]);
        expect.soft(part.querySelector("h2")!.textContent).toBe(IMAGE_GUIDE.title);
        expect.soft(rows(page)).toEqual(as(IMAGE_GUIDE.examples, ROBOT_PARTS));
        const credit = part.lastElementChild as HTMLElement;
        expect.soft([credit.className, credit.textContent]).toEqual(["credit", robotCredit()]);
        expect.soft([...credit.querySelectorAll("a")].map((link) => [link.getAttribute("href"), link.textContent, link.getAttribute("target"), link.getAttribute("rel")])).toEqual([[ROBOT_CREDIT.licence.href, ROBOT_CREDIT.licence.words, "_blank", "noopener noreferrer"]]);
    });

    it("says only what is so on the network: where nothing is said of pictures being paid for, or a no, it has exactly the examples that need nothing, and the credit all the same", () => {
        // (Some of the library's examples need something of the network and some nothing: so this is a comparison of something.)
        expect.soft([free.length > 0, free.length < IMAGE_GUIDE.examples.length]).toEqual([true, true]);
        const said: [string, Drawn | undefined][] = [
            ["nothing handed over", undefined],
            ["nothing said", { robots: ROBOT_PARTS }],
            ["a no", { robots: ROBOT_PARTS, paid: false }],
            ["not a plain yes", { robots: ROBOT_PARTS, paid: "yes" as unknown as boolean }],
        ];
        for (const [what, drawn] of said) {
            const page = details({ back: "#how" }, drawn);
            expect.soft(rows(page), what).toEqual(as(free, drawn?.robots as RobotParts | undefined));
            expect.soft([section(page).querySelector("h2")!.textContent, section(page).lastElementChild!.textContent], what).toEqual([IMAGE_GUIDE.title, robotCredit()]);
        }
    });

    it("draws its examples as the page draws its images: with the parts only promised their rims at once and the robots once the parts are here; parts that could not be fetched leave the rims, and nothing is said or thrown", async () => {
        let arrive: (parts: RobotParts) => void = () => {};
        const page = details({ back: "#how" }, { robots: new Promise<RobotParts>((kept) => (arrive = kept)), paid: true });
        expect.soft(rows(page)).toEqual(as(IMAGE_GUIDE.examples));
        arrive(ROBOT_PARTS);
        await settle();
        expect.soft(rows(page)).toEqual(as(IMAGE_GUIDE.examples, ROBOT_PARTS));
        // (A robot is something to see: the two drawings are not one.)
        expect.soft(as(IMAGE_GUIDE.examples, ROBOT_PARTS)).not.toEqual(as(IMAGE_GUIDE.examples));
        // (What nobody took of a promise that failed is told to the process: heard here.)
        const thrown: string[] = [];
        const heard = (reason: unknown) => void thrown.push(String(reason));
        process.on("unhandledRejection", heard);
        const failed = details({ back: "#how" }, { robots: Promise.reject(new Error("no parts")), paid: true });
        await settle();
        process.off("unhandledRejection", heard);
        expect.soft(thrown).toEqual([]);
        expect.soft(rows(failed)).toEqual(as(IMAGE_GUIDE.examples));
        expect.soft(failed.textContent).not.toMatch(/no parts/i);
    });
});

describe("the page's watches", () => {
    it("are closed when it is taken away, and what it was asked to make no longer draws it", async () => {
        const page = await open({ hold: true });
        expect.soft(page.hooks.watching()).toBe(2);
        page.mounted.stop();
        expect.soft(page.hooks.watching()).toBe(0);
        const before = page.root.innerHTML;
        page.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        expect.soft(page.root.innerHTML).toBe(before);
    });
});
