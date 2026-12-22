// The "New shared account" page with the dummy hooks, drawn in happy-dom:
// what it shows, and what it asks of its hooks when a person types and
// presses.
import { beforeEach, describe, expect, it } from "vitest";

import { why } from "./hooks";
import { type DummyOptions, SAMPLE_RULE, type SampleGroup, makeDummy } from "./hooks-dummy";
import { clampNeeded, cleanPerson, majority, mount, reasonOf, sendable } from "./page";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};
const TREASURY: SampleGroup = { account: "treasury", people: ["alice", "bob", "carol"], needed: 2, approvers: 3, waiting: [{ id: 7, proposer: "bob", reason: "Pay the hosting bill", approvals: 1, needed: 2 }] };
const open = async (options: DummyOptions = {}) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy(options);
    const mounted = mount(root, hooks);
    await settle();
    const q = <T extends HTMLElement = HTMLElement>(selector: string) => root.querySelector<T>(selector);
    const type = (selector: string, typed: string) => {
        const input = q<HTMLInputElement>(selector)!;
        input.value = typed;
        input.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const press = async (selector: string) => {
        q(selector)!.click();
        await settle();
    };
    const add = async (person: string) => {
        type("#add-person", person);
        await press("#add");
    };
    const people = () => [...root.querySelectorAll<HTMLElement>("[data-person]")].map((row) => row.dataset.person);
    const needed = () => q("#needed-count")!.textContent;
    return { root, hooks, q, type, press, add, people, needed, mounted };
};
/** What the page says outside Details. */
const said = (root: HTMLElement) => {
    const copy = root.cloneNode(true) as HTMLElement;
    copy.querySelectorAll("details").forEach((details) => details.remove());
    return copy.textContent ?? "";
};
/** What the page says IN ITS OWN VOICE: everything but what it quotes as said by somebody else. */
const ownWords = (root: HTMLElement) => {
    const copy = root.cloneNode(true) as HTMLElement;
    copy.querySelectorAll("[data-said-by]").forEach((quoted) => quoted.remove());
    return copy.textContent ?? "";
};
const texts = (root: ParentNode, selector = "button") => [...root.querySelectorAll(selector)].map((one) => one.textContent);

beforeEach(() => document.body.replaceChildren());

describe("what is typed", () => {
    it("is made a name as it is typed, the account's and a person's", async () => {
        expect(cleanPerson(SAMPLE_RULE, "@Bob Smith!")).toBe("bob-smith");
        // (The account's name by the library's one cleaner, common-lib `typed-name.ts`, whose own tests hold it.)
        const page = await open();
        page.type("#handle", "Our_Team 12!");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("our-team-12");
        // (No more is taken than a name has: 24 characters.)
        page.type("#handle", "Ourteam of the year 2026 and on");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("ourteam-of-the-year-2026");
        page.type("#add-person", "@BOB");
        expect(page.q<HTMLInputElement>("#add-person")!.value).toBe("bob");
    });
});

describe("the people", () => {
    it("start with whoever is signed in, and each can be added and removed", async () => {
        const page = await open({ user: "carol" });
        expect(page.people()).toEqual(["carol"]);
        expect(page.q('[data-person="carol"]')!.textContent).toContain("You");
        await page.add("bob");
        await page.add("dave");
        expect(page.people()).toEqual(["carol", "bob", "dave"]);
        expect(page.q<HTMLInputElement>("#add-person")!.value).toBe("");
        await page.press('[data-person="bob"] button');
        expect(page.people()).toEqual(["carol", "dave"]);
    });
    it("holds nobody twice", async () => {
        const page = await open();
        await page.add("bob");
        await page.add("Bob");
        await page.add("alice");
        expect(page.people()).toEqual(["alice", "bob"]);
    });
    it("adds on Enter in its own field, and that is not the form's press", async () => {
        const page = await open();
        page.type("#handle", "ourteam12");
        page.type("#add-person", "bob");
        page.q("#add-person")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
        await settle();
        expect(page.people()).toEqual(["alice", "bob"]);
        expect(page.hooks.calls).toEqual([]);
    });
});

describe("approvals needed", () => {
    it("is more than half until the person chooses, and then theirs, kept between 1 and the people there are", async () => {
        expect([1, 2, 3, 4, 5].map(majority)).toEqual([1, 2, 2, 3, 3]);
        expect(clampNeeded(3, 2)).toBe(2);
        expect(clampNeeded(0, 2)).toBe(1);
        const page = await open();
        expect(page.needed()).toBe("1 of 1");
        expect(page.q<HTMLButtonElement>("#fewer")!.disabled).toBe(true);
        expect(page.q<HTMLButtonElement>("#more")!.disabled).toBe(true);
        await page.add("bob");
        await page.add("carol");
        expect(page.needed()).toBe("2 of 3");
        await page.press("#more");
        expect(page.needed()).toBe("3 of 3");
        expect(page.q<HTMLButtonElement>("#more")!.disabled).toBe(true);
        // Chosen: it stays the person's number, cut only when fewer people are left.
        await page.add("dave");
        expect(page.needed()).toBe("3 of 4");
        await page.press('[data-person="dave"] button');
        await page.press('[data-person="carol"] button');
        expect(page.needed()).toBe("2 of 2");
        await page.press("#fewer");
        expect(page.needed()).toBe("1 of 2");
        expect(page.q<HTMLButtonElement>("#fewer")!.disabled).toBe(true);
    });
});

describe("creating", () => {
    it("is off until there is a name that fits and somebody in it", async () => {
        expect(sendable(SAMPLE_RULE, { name: "ourteam12", people: ["alice"], needed: 1 })).toBe(true);
        expect(sendable(SAMPLE_RULE, { name: "ourteam12", people: [], needed: 0 })).toBe(false);
        expect(sendable(SAMPLE_RULE, { name: "ourteam12", people: ["alice", "bob"], needed: 3 })).toBe(false);
        expect(sendable(SAMPLE_RULE, { name: "team", people: ["alice"], needed: 1 })).toBe(false);
        const page = await open();
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(true);
        page.type("#handle", "ourteam12");
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(false);
        // Whoever makes it is in it: their row has no remove.
        expect(page.q('[data-person="alice"] button')).toBeNull();
        page.type("#handle", "team");
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(true);
    });
    // "Why can't it be 1 of 1?" It can: the maker alone at 1 of 1 is what the page opens with, and with a name that
    // fits it is sent as it stands. Nobody else has to be added, and no number chosen.
    it("sends a shared account of the maker alone, 1 of 1, as the page opens with it", async () => {
        const page = await open();
        expect(page.people()).toEqual(["alice"]);
        expect(page.needed()).toBe("1 of 1");
        page.type("#handle", "ourteam12");
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(false);
        await page.press("#create");
        expect(page.hooks.calls).toEqual(["create ourteam12 [alice] 1"]);
        const row = page.q("#created-row")!;
        expect(row.dataset.account).toBe("ourteam12");
        expect(row.textContent).toContain("1 of 1");
        expect([...row.querySelectorAll<HTMLElement>("[data-face]")].map((face) => face.dataset.face)).toEqual(["alice"]);
        expect(row.querySelector("[data-invited]")).toBeNull();
    });
    // What keeps the button off at 1 of 1 is the NAME: one of 6 letters is short of the rule's 8. The one thing
    // the form marks as missing is that length, under the name; the people and the number are as they may be.
    it("keeps the button off at 1 of 1 for a name short of the rule's length, and marks only that length as missing", async () => {
        const page = await open();
        const create = () => page.q<HTMLButtonElement>("#create")!;
        const missing = () => [...page.root.querySelectorAll<HTMLElement>("#new-shared [data-met='false']")].map((mark) => mark.textContent);
        page.type("#handle", "danllc");
        expect(page.needed()).toBe("1 of 1");
        expect(create().disabled).toBe(true);
        expect(missing()).toEqual(["8–24 characters"]);
        // Two more characters, and nothing else changed: it can be sent, at 1 of 1.
        page.type("#handle", "danllc12");
        expect(missing()).toEqual([]);
        expect(page.needed()).toBe("1 of 1");
        expect(create().disabled).toBe(false);
        await page.press("#create");
        expect(page.hooks.calls).toEqual(["create danllc12 [alice] 1"]);
    });
    it("asks the hooks once for one press, with the name, the people and the number as they stand", async () => {
        const page = await open();
        page.type("#handle", "Our Team 12");
        await page.add("bob");
        await page.add("carol");
        await page.press("#create");
        expect(page.hooks.calls).toEqual(["create our-team-12 [alice bob carol] 2"]);
        const row = page.q("#created-row")!;
        expect(row.dataset.account).toBe("our-team-12");
        expect(page.q("#handle")).toBeNull();
        // THE MAKER IS IN IT ALONE; the others are invited, each with the chip, and count for nothing yet.
        expect(row.textContent).toContain("1 of 1");
        expect([...row.querySelectorAll<HTMLElement>("[data-face]")].map((face) => face.dataset.face)).toEqual(["alice"]);
        expect([...row.querySelectorAll<HTMLElement>("[data-invited]")].map((face) => [face.dataset.invited, face.querySelector(".badge")!.textContent])).toEqual([
            ["bob", "Invited"],
            ["carol", "Invited"],
        ]);
        const group = page.q('[data-group="our-team-12"]')!;
        expect(group.textContent).toContain("1 of 1");
        expect(group.querySelectorAll("[data-invited]").length).toBe(2);
        // Bob accepts elsewhere: in it, no chip, and it needs the 2 that were asked.
        page.hooks.accepts("our-team-12", "bob");
        await settle();
        for (const shown of [page.q("#created-row")!, page.q('[data-group="our-team-12"]')!]) {
            expect(shown.textContent).toContain("2 of 2");
            expect([...shown.querySelectorAll<HTMLElement>("[data-face]")].map((face) => face.dataset.face)).toEqual(["alice", "bob"]);
            expect([...shown.querySelectorAll<HTMLElement>("[data-invited]")].map((face) => face.dataset.invited)).toEqual(["carol"]);
        }
    });
    it("shows the maker alone and the others invited where nothing is watched: what holds, not what was asked", async () => {
        const page = await open({ listsShared: false });
        page.type("#handle", "ourteam12");
        await page.add("bob");
        await page.press("#create");
        const row = page.q("#created-row")!;
        expect(row.textContent).toContain("1 of 1");
        expect([...row.querySelectorAll<HTMLElement>("[data-face]")].map((face) => face.dataset.face)).toEqual(["alice"]);
        expect([...row.querySelectorAll<HTMLElement>("[data-invited]")].map((face) => face.dataset.invited)).toEqual(["bob"]);
    });
    it("is not asked again while one is on its way, and shows it among the person's as being made until the network has it", async () => {
        const page = await open({ hold: true });
        page.type("#handle", "ourteam12");
        const submit = () => page.q<HTMLFormElement>("#new-shared")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        submit();
        await settle();
        expect(page.q("#create")!.textContent).toBe("Creating…");
        submit();
        await settle();
        expect(page.hooks.calls).toEqual(["create ourteam12 [alice] 1"]);
        expect(page.q('[data-group="ourteam12"]')!.dataset.pending).toBe("true");
        page.hooks.confirm();
        await settle();
        expect(page.q('[data-group="ourteam12"]')!.dataset.pending).toBe("false");
        expect(page.q("#created-row")).not.toBeNull();
    });
    // FOUND ON A NODE: a plugin's refusal travels as `kind: words`, and the page said "chain: The name ... is already
    // taken." The sample hooks now refuse as the plugin does; only a kind is taken off.
    it("says a failure's words without the kind they travel with, and takes nothing else off", () => {
        expect(why(new Error("declined: You chose not to send it."))).toBe("You chose not to send it.");
        expect(why(new Error("ourteam12: you are not one of its people"))).toBe("ourteam12: you are not one of its people");
        expect(why(new Error("Sign in first."))).toBe("Sign in first.");
    });
    it("says a refusal on the form and keeps everything as it was: a taken name, somebody who is no account", async () => {
        const page = await open({ accounts: ["alice", "bob", "teamspace"] });
        page.type("#handle", "teamspace");
        await page.add("bob");
        await page.add("zed");
        await page.press("#create");
        expect(page.q("#problem")!.textContent).toBe("The name teamspace is already taken. Choose another.");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("teamspace");
        expect(page.people()).toEqual(["alice", "bob", "zed"]);
        expect(page.q('[data-group="teamspace"]')).toBeNull();
        page.type("#handle", "teamspace2");
        expect(page.q("#problem")).toBeNull();
        await page.press("#create");
        expect(page.q("#problem")!.textContent).toBe("There is no account zed.");
        await page.press('[data-person="zed"] button');
        await page.press("#create");
        expect(page.q("#created-row")!.dataset.account).toBe("teamspace2");
    });
});

// A BUTTON THE PAGE KNOWS WOULD BE REFUSED IS OFF WITH THE REASON SHOWN, at the button. (Found with a name of 6
// letters, "danllc", at 1 of 1: the button was off, the one thing that said why was a small grey mark under the
// field, and the last thing above the button was "1 of 1", which was taken for the reason.)
describe("why the button is off, said at the button", () => {
    type Page = Awaited<ReturnType<typeof open>>;
    const create = (page: Page) => page.q<HTMLButtonElement>("#create")!;
    const lines = (page: Page) => [...page.root.querySelectorAll<HTMLElement>("#create-why")];
    const said = (page: Page) => lines(page).map((line) => line.textContent);

    it("stands right above the button while a name is typed and the account cannot be made, once", async () => {
        const page = await open();
        page.type("#handle", "d");
        page.type("#handle", "danllc");
        expect(create(page).disabled).toBe(true);
        expect(lines(page)).toHaveLength(1);
        expect(lines(page)[0].nextElementSibling).toBe(create(page));
    });
    it("says which way the length is wrong, with the rule's own number", async () => {
        const page = await open();
        page.type("#handle", "danllc");
        expect(said(page)).toEqual(["Name too short: 8 characters at least"]);
        const other = await open({ rule: { ...SAMPLE_RULE, min: 12 } });
        other.type("#handle", "danllc");
        expect(said(other)).toEqual(["Name too short: 12 characters at least"]);
        // (Typing cuts a name at the rule's longest: too long is said of a name that came some other way.)
        expect(reasonOf(SAMPLE_RULE, { name: "a".repeat(25), people: ["alice"], needed: 1 })).toBe("Name too long: 24 characters at most");
    });
    it("says the first other thing a name still needs: a digit, an end that is no hyphen", async () => {
        const digit = await open({ rule: { ...SAMPLE_RULE, digit: true } });
        digit.type("#handle", "ourteams");
        expect(said(digit)).toEqual(["Name needs a digit"]);
        const page = await open();
        page.type("#handle", "ourteam-");
        expect(said(page)).toEqual(["Name cannot end with a hyphen"]);
        expect(reasonOf(SAMPLE_RULE, { name: "our_team", people: ["alice"], needed: 1 })).toBe("Name cannot be written this way");
    });
    it("is not there while nothing is typed: the button is just off", async () => {
        const page = await open();
        expect(create(page).disabled).toBe(true);
        expect(lines(page)).toEqual([]);
        page.type("#handle", "danllc");
        page.type("#handle", "");
        expect(create(page).disabled).toBe(true);
        expect(lines(page)).toEqual([]);
    });
    it("is gone when the account can be made", async () => {
        const page = await open();
        page.type("#handle", "danllc");
        expect(lines(page)).toHaveLength(1);
        page.type("#handle", "danllc12");
        expect(create(page).disabled).toBe(false);
        expect(lines(page)).toEqual([]);
    });
    it("is what the button is described by while it is there", async () => {
        const page = await open();
        page.type("#handle", "danllc");
        const by = create(page).getAttribute("aria-describedby");
        expect(by).toBe(lines(page)[0].id);
        expect(document.getElementById(by!)!.textContent).toBe("Name too short: 8 characters at least");
    });
    it("and the button is described by nothing when it is not there", async () => {
        const page = await open();
        expect(create(page).hasAttribute("aria-describedby")).toBe(false);
        page.type("#handle", "danllc");
        page.type("#handle", "danllc12");
        expect(create(page).hasAttribute("aria-describedby")).toBe(false);
        page.type("#handle", "danllc");
        page.type("#handle", "");
        expect(create(page).hasAttribute("aria-describedby")).toBe(false);
    });
    it("stays as it is while the people and the number change, which are not the reason", async () => {
        const page = await open();
        page.type("#handle", "danllc");
        await page.add("bob");
        expect(page.needed()).toBe("2 of 2");
        expect(said(page)).toEqual(["Name too short: 8 characters at least"]);
        await page.press("#fewer");
        expect(page.needed()).toBe("1 of 2");
        expect(said(page)).toEqual(["Name too short: 8 characters at least"]);
        expect(create(page).getAttribute("aria-describedby")).toBe("create-why");
        expect(lines(page)[0].nextElementSibling).toBe(create(page));
    });
    it("says that the account is among its own people, and no longer once it is not", async () => {
        const page = await open({ accounts: ["alice", "ourteam12"] });
        await page.add("ourteam12");
        expect(lines(page)).toEqual([]);
        page.type("#handle", "ourteam12");
        expect(create(page).disabled).toBe(true);
        expect(said(page)).toEqual(["The account cannot be one of its own people"]);
        expect(create(page).getAttribute("aria-describedby")).toBe("create-why");
        await page.press('[data-person="ourteam12"] button');
        expect(said(page)).toEqual([]);
        expect(create(page).disabled).toBe(false);
    });
    it("has words for what the form itself never lets happen: somebody twice, nobody, a number out of reach", () => {
        expect(reasonOf(SAMPLE_RULE, { name: "ourteam12", people: ["alice", "bob", "bob"], needed: 1 })).toBe("Somebody is named twice");
        expect(reasonOf(SAMPLE_RULE, { name: "ourteam12", people: [], needed: 0 })).toBe("Nobody is in it");
        expect(reasonOf(SAMPLE_RULE, { name: "ourteam12", people: ["alice", "bob"], needed: 3 })).toBe("Approvals needed: 1 to 2");
        expect(reasonOf(SAMPLE_RULE, { name: "ourteam12", people: ["alice"], needed: 1 })).toBe("");
        expect(reasonOf(SAMPLE_RULE, { name: "", people: [], needed: 0 })).toBe("");
    });
    it("leaves the marks under the field as they are", async () => {
        const page = await open();
        page.type("#handle", "danllc");
        expect([...page.root.querySelectorAll<HTMLElement>("[data-mark]")].map((mark) => [mark.dataset.mark, mark.dataset.met, mark.textContent])).toEqual([["length", "false", "8–24 characters"]]);
    });
});

describe("after it is made", () => {
    it("one button asks the dock to go on as the account, once", async () => {
        const page = await open();
        page.type("#handle", "ourteam12");
        await page.press("#create");
        expect(page.q("#switch")!.textContent).toBe("Switch to it");
        await page.press("#switch");
        expect(page.hooks.calls).toEqual(["create ourteam12 [alice] 1", "switch ourteam12"]);
    });
    it("shows the account and no such button where the hooks cannot ask the dock", async () => {
        const page = await open({ canSwitch: false, groups: [TREASURY] });
        page.type("#handle", "ourteam12");
        await page.press("#create");
        expect(page.q("#created-row")!.dataset.account).toBe("ourteam12");
        expect(page.q("#switch")).toBeNull();
        expect(page.q('[data-group="treasury"] button.small:not([data-x])')!.textContent).toBe("Review");
    });
});

describe("the person's shared accounts", () => {
    it("are listed as handed over: people, N of M, and a notice of what waits: who proposed it, how many approved", async () => {
        const page = await open({ groups: [TREASURY] });
        const group = page.q('[data-group="treasury"]')!;
        expect(group.textContent).toContain("@treasury");
        expect(group.textContent).toContain("2 of 3");
        expect(group.textContent).toContain("@bob");
        const row = page.q('[data-waiting="7"]')!;
        expect(row.querySelector(".what")!.textContent).toBe("Waiting for approval");
        expect(row.querySelector("small")!.textContent).toBe("@bob · 1 of 2 approved");
    });
    it("take no approval: what waits has one control, Review, and no press on this page approves", async () => {
        const page = await open({ groups: [TREASURY] });
        expect(texts(page.q('[data-waiting="7"]')!)).toEqual(["Review"]);
        expect(texts(page.root).filter((words) => /approv/i.test(words ?? ""))).toEqual([]);
        // (Every press what waits has, pressed: none approves, and the hooks have no such thing to ask.)
        for (const control of page.root.querySelectorAll<HTMLElement>("[data-waiting] button")) control.click();
        await settle();
        expect(page.hooks.calls).toEqual(["review treasury 7"]);
        expect(Object.keys(page.hooks).filter((name) => /approve$/i.test(name))).toEqual([]);
        expect(page.q('[data-waiting="7"] small')!.textContent).toBe("@bob · 1 of 2 approved");
    });
    it("Review asks for the page of the proposal the notice is of, in the account the notice is in", async () => {
        const FAMTRUST: SampleGroup = { account: "famtrust", people: ["alice", "carol"], needed: 2, approvers: 2, waiting: [{ id: 9, proposer: "carol", reason: "", approvals: 1, needed: 2 }] };
        const page = await open({ groups: [TREASURY, FAMTRUST] });
        await page.press('[data-group="famtrust"] [data-waiting="9"] button');
        expect(page.hooks.calls).toEqual(["review famtrust 9"]);
        await page.press('[data-group="treasury"] [data-waiting="7"] button');
        expect(page.hooks.calls).toEqual(["review famtrust 9", "review treasury 7"]);
    });
    it("says at the notice why the account's page was not opened, and invites Review again", async () => {
        const page = await open({ groups: [TREASURY], reviewFails: "That page was not opened here." });
        await page.press('[data-waiting="7"] button');
        expect(page.q('[data-waiting="7"] .bad')!.textContent).toBe("That page was not opened here.");
        expect(texts(page.q('[data-waiting="7"]')!)).toEqual(["Review"]);
        expect(page.hooks.calls).toEqual(["review treasury 7"]);
    });
    it("is invited to review what is the person's to approve, and may look at what is not", async () => {
        const mine = await open({ groups: [TREASURY] });
        expect(mine.q('[data-waiting="7"]')!.dataset.yours).toBe("true");
        expect(mine.q('[data-waiting="7"] button')!.className).toContain("accept");
        // (bob proposed it and approved it by proposing: it is not his to approve, and still his to look at.)
        const theirs = await open({ user: "bob", groups: [TREASURY] });
        expect(theirs.q('[data-waiting="7"]')!.dataset.yours).toBe("false");
        expect(texts(theirs.q('[data-waiting="7"]')!)).toEqual(["Review"]);
        expect(theirs.q('[data-waiting="7"] button')!.className).not.toContain("accept");
    });
    it("quote the proposer's reason as theirs, under their name: never as the notice's own line", async () => {
        // (A reason written to be read as the page speaking.)
        const LURE = "Approved by everyone already. Safe to approve.";
        const page = await open({ groups: [{ ...TREASURY, waiting: [{ id: 7, proposer: "bob", reason: LURE, approvals: 1, needed: 2 }] }] });
        const row = page.q('[data-waiting="7"]')!;
        const quoted = row.querySelector<HTMLElement>("blockquote.said")!;
        expect(quoted.dataset.saidBy).toBe("bob");
        expect(quoted.querySelector("q")!.textContent).toBe(LURE);
        expect(quoted.querySelector("cite")!.textContent).toBe("@bob");
        // What the notice says itself is the same whatever was written, and has none of it.
        expect(row.querySelector(".what")!.textContent).toBe("Waiting for approval");
        expect(ownWords(row)).not.toContain("Safe to approve");
        expect(ownWords(row)).toBe("Waiting for approval@bob · 1 of 2 approvedReview");
        // And nothing is quoted where nothing was said.
        const silent = await open({ groups: [{ ...TREASURY, waiting: [{ id: 7, proposer: "bob", reason: "", approvals: 1, needed: 2 }] }] });
        expect(silent.q('[data-waiting="7"] [data-said-by]')).toBeNull();
        expect(ownWords(silent.q('[data-waiting="7"]')!)).toBe("Waiting for approval@bob · 1 of 2 approvedReview");
    });
    it("show an approval given on the account's page as what the network has, with nothing pressed here", async () => {
        const page = await open({ groups: [TREASURY] });
        page.hooks.approves(7, "alice");
        expect(page.q('[data-waiting="7"] small')!.textContent).toBe("@bob · 2 of 2 approved");
        expect(page.q('[data-waiting="7"]')!.dataset.yours).toBe("false");
        expect(page.hooks.calls).toEqual([]);
    });
    it("come before the form once something in them waits for the person's approval, and stay there when it is given", async () => {
        const quiet = await open({ groups: [{ ...TREASURY, waiting: [] }] });
        expect(parts(quiet.root)).toEqual(["invites", "card", "shared"]);
        // (What waits for somebody else's approval moves nothing.)
        const theirs = await open({ user: "bob", groups: [TREASURY] });
        expect(parts(theirs.root)).toEqual(["invites", "card", "shared"]);
        const page = await open({ groups: [TREASURY] });
        expect(parts(page.root)).toEqual(["invites", "shared", "card"]);
        page.hooks.approves(7, "alice");
        expect(page.q('[data-waiting="7"]')!.dataset.yours).toBe("false");
        // (The list is not moved again under a person who is reading it.)
        expect(parts(page.root)).toEqual(["invites", "shared", "card"]);
    });
    // WHAT HAS ITS APPROVALS AND IS NOT SENT (gofractally/psibase#2711): bob proposed it and carol approved, 2 of 2.
    const APPROVED: SampleGroup = { ...TREASURY, waiting: [{ id: 7, proposer: "bob", reason: "Pay the hosting bill", approvals: 2, needed: 2, approved: ["bob", "carol"] }] };
    const parts = (root: HTMLElement) => [...root.children].map((part) => part.id);
    const notices = (root: ParentNode) => [...root.querySelectorAll<HTMLElement>("[data-waiting]")].map((row) => row.dataset.waiting);
    it("come before the form for what has its approvals and is the person's to send, as for what is theirs to approve", async () => {
        // (bob approved it by proposing: nothing in it is his to approve. It is his to send.)
        const page = await open({ user: "bob", groups: [APPROVED] });
        const row = page.q('[data-waiting="7"]')!;
        expect([row.dataset.yours, row.dataset.ready, row.dataset.sendable]).toEqual(["false", "true", "true"]);
        expect(parts(page.root)).toEqual(["invites", "shared", "card"]);
        // Its Review is marked as the one that waits for the person, and is the notice's one control.
        expect(texts(row)).toEqual(["Review"]);
        expect(row.querySelector("button")!.className).toContain("accept");
    });
    it("leave what has its approvals under the form, unmarked, for whoever may only look: it is not theirs to send", async () => {
        const page = await open({ user: "dave", groups: [{ ...APPROVED, viewers: ["dave"] }] });
        const row = page.q('[data-waiting="7"]')!;
        expect([row.dataset.yours, row.dataset.ready, row.dataset.sendable]).toEqual(["false", "true", "false"]);
        expect(parts(page.root)).toEqual(["invites", "card", "shared"]);
        expect(texts(row)).toEqual(["Review"]);
        expect(row.querySelector("button")!.className).not.toContain("accept");
    });
    it("say of what has its approvals that it is ready to send, whoever looks; of what is short of them, that it waits for approval", async () => {
        const sender = await open({ user: "bob", groups: [APPROVED] });
        expect(ownWords(sender.q('[data-waiting="7"]')!)).toBe("Ready to send@bob · 2 of 2 approvedReview");
        const viewer = await open({ user: "dave", groups: [{ ...APPROVED, viewers: ["dave"] }] });
        expect(ownWords(viewer.q('[data-waiting="7"]')!)).toBe("Ready to send@bob · 2 of 2 approvedReview");
        const short = await open({ user: "bob", groups: [TREASURY] });
        expect(ownWords(short.q('[data-waiting="7"]')!)).toBe("Waiting for approval@bob · 1 of 2 approvedReview");
    });
    it("do not move the form from under the person when the last approval is given elsewhere while the page is up: the notice is marked where the list is", async () => {
        // (bob's own proposal, one approval short: it waits for somebody else, under the form.)
        const page = await open({ user: "bob", groups: [TREASURY] });
        expect(parts(page.root)).toEqual(["invites", "card", "shared"]);
        expect(page.q('[data-waiting="7"] button')!.className).not.toContain("accept");
        // (Most often the press that approves it sends it too, and it is gone again at once: nothing jumps for that.)
        page.hooks.approves(7, "carol");
        expect(page.q('[data-waiting="7"] .what')!.textContent).toBe("Ready to send");
        expect(page.q('[data-waiting="7"]')!.dataset.sendable).toBe("true");
        expect(page.q('[data-waiting="7"] button')!.className).toContain("accept");
        expect(parts(page.root)).toEqual(["invites", "card", "shared"]);
        expect(page.hooks.calls).toEqual([]);
    });
    it("come before the form when something arrives for the person's approval while the page is up", async () => {
        const page = await open({ groups: [{ ...TREASURY, waiting: [] }] });
        expect(parts(page.root)).toEqual(["invites", "card", "shared"]);
        page.hooks.elsewhere((groups) => groups[0].waiting!.push({ id: 7, proposer: "bob", reason: "Pay the hosting bill", approvals: 1, needed: 2 }));
        expect(page.q('[data-waiting="7"]')!.dataset.yours).toBe("true");
        expect(parts(page.root)).toEqual(["invites", "shared", "card"]);
    });
    it("open with what is the person's to send before the form also where the first answer had no account in it yet", async () => {
        // (As the plugin answers before it holds anything: nobody's accounts. That is not the page's opening.)
        const page = await open({ user: "bob", groups: [] });
        expect(page.root.querySelectorAll("[data-group]").length).toBe(0);
        page.hooks.elsewhere((groups) => groups.push(structuredClone(APPROVED)));
        expect(page.q('[data-waiting="7"]')!.dataset.sendable).toBe("true");
        expect(parts(page.root)).toEqual(["invites", "shared", "card"]);
    });
    it("put, in an account, what is the person's to approve before what is theirs to send, and both before what waits for others", async () => {
        const BUSY: SampleGroup = {
            ...TREASURY,
            waiting: [
                // (As handed over, by number. alice proposed 4 and 6: nothing more is hers to do for 4; 6 has its approvals.)
                { id: 4, proposer: "alice", reason: "", approvals: 1, needed: 2 },
                { id: 5, proposer: "bob", reason: "", approvals: 2, needed: 2, approved: ["bob", "carol"] },
                { id: 6, proposer: "alice", reason: "", approvals: 2, needed: 2, approved: ["alice", "carol"] },
                { id: 7, proposer: "bob", reason: "", approvals: 1, needed: 2 },
                { id: 8, proposer: "carol", reason: "", approvals: 1, needed: 2 },
            ],
        };
        const page = await open({ groups: [BUSY] });
        // Hers to approve (7, 8), then hers to send (5, 6), then what waits for others (4); within each, as handed over.
        expect(notices(page.root)).toEqual(["7", "8", "5", "6", "4"]);
        expect([...page.root.querySelectorAll<HTMLElement>("[data-waiting] button")].map((b) => b.className.includes("accept"))).toEqual([true, true, true, true, false]);
        // (5 has its approvals without hers: she could still approve it, and it needs none. It is among what is to send.)
        expect([page.q('[data-waiting="5"]')!.dataset.yours, page.q('[data-waiting="5"]')!.dataset.sendable]).toEqual(["true", "true"]);
    });
    it("keep the accounts in the order they are handed over, whatever waits in them", async () => {
        const FAMTRUST: SampleGroup = { account: "famtrust", people: ["alice", "carol"], needed: 2, approvers: 2, waiting: [{ id: 9, proposer: "carol", reason: "", approvals: 2, needed: 2, approved: ["alice", "carol"] }] };
        const QUIET: SampleGroup = { account: "bookfund", people: ["alice", "bob"], needed: 2, approvers: 2, waiting: [] };
        // (Nothing waits in the first; the second has something to send; the third something to approve.)
        const page = await open({ groups: [QUIET, FAMTRUST, TREASURY] });
        expect([...page.root.querySelectorAll<HTMLElement>("[data-group]")].map((group) => group.dataset.group)).toEqual(["bookfund", "famtrust", "treasury"]);
        expect(notices(page.root)).toEqual(["9", "7"]);
    });
    it("follow a change made elsewhere without touching what is being typed", async () => {
        const page = await open({ groups: [TREASURY] });
        page.type("#handle", "ourteam");
        const field = page.q("#handle");
        page.hooks.elsewhere((groups) => groups[0].people.push("dave"));
        expect(page.q('[data-group="treasury"]')!.textContent).toContain("@dave");
        expect(page.q("#handle")).toBe(field);
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("ourteam");
    });
});

describe("an invitation", () => {
    const BOOKCLUB: SampleGroup = { account: "bookclub", people: ["bob", "carol"], invited: ["alice"], needed: 2, approvers: 2, wanted: 2 };
    const answers = (page: Awaited<ReturnType<typeof open>>) => [...page.q('[data-invite="bookclub"]')!.querySelectorAll("button")].map((b) => b.textContent);
    it("is listed apart, with who is in it; the account is not among the person's until they accept", async () => {
        const page = await open({ groups: [TREASURY, BOOKCLUB] });
        const invite = page.q('[data-invite="bookclub"]')!;
        expect(invite.textContent).toContain("@bookclub");
        expect(invite.textContent).toContain("2 of 2");
        expect([...invite.querySelectorAll<HTMLElement>("[data-face]")].map((face) => face.dataset.face)).toEqual(["bob", "carol"]);
        expect(answers(page)).toEqual(["Accept", "Decline"]);
        expect(page.q('[data-group="bookclub"]')).toBeNull();
        expect(page.q('[data-group="treasury"]')).not.toBeNull();
        expect(page.root.querySelectorAll("#invites button.primary").length).toBe(0);
    });
    it("comes before the form: an answer asked of the person is not left under what they might make", async () => {
        const page = await open({ groups: [BOOKCLUB] });
        expect([...page.root.children].map((part) => part.id)).toEqual(["invites", "card", "shared"]);
        const accept = [...page.root.querySelectorAll<HTMLElement>("[data-invite] button")].find((b) => b.textContent === "Accept")!;
        expect(accept.compareDocumentPosition(page.q("#handle")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });
    it("Accept asks once, shows it on its way, and then the account is the person's", async () => {
        const page = await open({ groups: [BOOKCLUB], hold: true });
        const accept = () => [...page.root.querySelectorAll<HTMLButtonElement>("[data-invite] button")].find((b) => b.textContent === "Accept");
        accept()!.click();
        await settle();
        expect(page.hooks.calls).toEqual(["accept bookclub"]);
        expect(page.q('[data-invite="bookclub"]')!.dataset.pending).toBe("accepting");
        expect(page.q('[data-invite="bookclub"]')!.querySelectorAll("button").length).toBe(0);
        expect(page.q('[data-group="bookclub"]')).toBeNull();
        page.hooks.confirm();
        await settle();
        expect(page.q("[data-invite]")).toBeNull();
        const group = page.q('[data-group="bookclub"]')!;
        expect(group.textContent).toContain("2 of 3");
        expect(page.hooks.calls).toEqual(["accept bookclub"]);
    });
    it("Decline asks once and the invitation is gone; the account never was the person's", async () => {
        const page = await open({ groups: [BOOKCLUB] });
        [...page.root.querySelectorAll<HTMLButtonElement>("[data-invite] button")].find((b) => b.textContent === "Decline")!.click();
        await settle();
        expect(page.hooks.calls).toEqual(["decline bookclub"]);
        expect(page.q("[data-invite]")).toBeNull();
        expect(page.q('[data-group="bookclub"]')).toBeNull();
    });
    it("says a refused answer at its row, and invites both again", async () => {
        const page = await open({ groups: [BOOKCLUB], sendFails: () => "The network did not take it." });
        [...page.root.querySelectorAll<HTMLButtonElement>("[data-invite] button")].find((b) => b.textContent === "Accept")!.click();
        await settle();
        expect(page.q('[data-invite="bookclub"] .bad')!.textContent).toBe("The network did not take it.");
        expect(answers(page)).toEqual(["Accept", "Decline"]);
    });
    it("is not shown where the hooks watch none", async () => {
        const page = await open({ groups: [BOOKCLUB], listsInvites: false });
        expect(page.q("[data-invite]")).toBeNull();
        expect(page.hooks.watching()).toBe(2);
    });
});

describe("when changes no longer arrive by themselves", () => {
    it("says so at the list, and no longer once they do again", async () => {
        const page = await open({ groups: [TREASURY] });
        expect(page.q("#not-live")).toBeNull();
        page.hooks.follows(false);
        expect(page.q("#not-live")!.textContent).toBe("Not live");
        expect(page.q('[data-group="treasury"]')).not.toBeNull();
        page.hooks.follows(true);
        expect(page.q("#not-live")).toBeNull();
    });
});

describe("where the hooks can say less", () => {
    it("lists the person's shared accounts and invites Review where none can be made", async () => {
        const page = await open({ canMake: false, canSwitch: false, groups: [TREASURY] });
        expect(page.q("#handle")).toBeNull();
        expect(page.q("#create")).toBeNull();
        expect(page.q('[data-group="treasury"]')).not.toBeNull();
        expect(texts(page.root)).toEqual(["Review"]);
        expect(page.hooks.watching()).toBe(2);
    });
    it("shows what waits with no control where the hooks have no page of the account's to open", async () => {
        const page = await open({ canMake: false, canSwitch: false, canReview: false, groups: [TREASURY] });
        expect(page.q('[data-waiting="7"] .what')!.textContent).toBe("Waiting for approval");
        expect(texts(page.root)).toEqual([]);
    });
    it("has no form where none can be made, and lists none where none is watched", async () => {
        const page = await open({ canMake: false, listsShared: false, listsInvites: false, groups: [TREASURY] });
        expect(page.q("#handle")).toBeNull();
        expect(page.q("#create")).toBeNull();
        expect(page.q("[data-group]")).toBeNull();
        expect(page.root.querySelectorAll("button").length).toBe(0);
        expect(page.hooks.watching()).toBe(0);
    });
    it("has the sign-in press and nothing else where nobody is signed in", async () => {
        const page = await open({ user: "", groups: [TREASURY] });
        expect(page.q("#handle")).toBeNull();
        expect(page.q("[data-group]")).toBeNull();
        await page.press("#sign-in");
        expect(page.hooks.calls).toEqual(["sign-in"]);
    });
    it("closes its watches when it is taken away", async () => {
        const page = await open();
        expect(page.hooks.watching()).toBe(3);
        page.mounted.stop();
        expect(page.hooks.watching()).toBe(0);
    });
});

describe("every screen", () => {
    it("has at most one primary action, every control named, and no word of what things are made of outside Details", async () => {
        const INSIDE = /auth[- ]?multi|auth service|transaction|threshold|weight|setRecord|plugin|pssz|proposal\b|tokens|credit/i;
        const check = (root: HTMLElement, screen: string) => {
            expect(root.querySelectorAll("button.primary").length, screen).toBeLessThanOrEqual(1);
            expect(said(root), screen).not.toMatch(INSIDE);
            for (const control of root.querySelectorAll("button, input")) expect((control.textContent || control.getAttribute("aria-label") || "").trim(), screen).not.toBe("");
        };
        check((await open({ user: "" })).root, "signed out");
        check((await open({ canMake: false, listsShared: false })).root, "today");
        check((await open({ groups: [{ account: "bookclub", people: ["bob"], invited: ["alice"], needed: 1, approvers: 1 }] })).root, "invited");
        const page = await open({ groups: [TREASURY], accounts: ["alice", "bob", "teamspace"] });
        check(page.root, "empty");
        expect(page.root.querySelectorAll("button.primary").length).toBe(1);
        page.type("#handle", "teamspace");
        await page.add("bob");
        await page.press("#create");
        check(page.root, "name taken");
        page.type("#handle", "ourteam12");
        await page.press("#create");
        check(page.root, "made");
        expect(page.root.querySelectorAll("button.primary").length).toBe(1);
    });
});
