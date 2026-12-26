// The making form of the app's first page ("New account") with the dummy hooks, drawn in happy-dom: what it shows,
// what it asks of its hooks when a person types and presses, and what the page keeps of the accounts it was asked to
// make (making.ts).
import { beforeEach, describe, expect, it } from "vitest";

import { GUIDE_PICTURE, type GuideImage, IMAGE_GUIDE, ROBOT_CREDIT, robotCredit } from "../../../../../user/CommonApi/common/packages/common-lib/src/image-guide";
import { namePreviewOf } from "../../../../../user/CommonApi/common/packages/common-lib/src/name-preview";
import { personCoin } from "../../../../../user/CommonApi/common/packages/common-lib/src/person-coin";
import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";
import { ROBOT_PARTS, type RobotParts } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

import { IMAGE_GUIDE_AT } from "./account-image";
import type { Amount, Live, NameQuote, NameRule, Token } from "./hooks";
import { type DummyOptions, SAMPLE_RULE, type SampleGroup, makeDummy } from "./hooks-dummy";
import { type Drawn, type MakingHooks, type Makings, NAME_IMAGE, figure, lacks, makingsOf, mountMaking, said } from "./making";
import { notAPersonsWord, wordsDrawn } from "./plain-words";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "alice1";
const PSI: Token = { name: "psi", coin: "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%2F%3E" };
const psi = (amount: number, precision = 4): Amount => ({ units: Math.round(amount * 10 ** precision), precision, token: PSI });
/** A price of the test's own, by the name's length: 9 and more 1 psi, each character fewer ten times that. */
const priced = (name: string): NameQuote => ({ total: psi(10 ** Math.max(0, 9 - name.length)) });
const SAVINGS: SampleGroup = { account: "savings22", people: [ME], needed: 1, approvers: 1 };

/** `shared.refusal`: the hooks' own answer of whether a name would be refused, in the test's hands (when it answers, and with what). */
const open = async (options: DummyOptions = {}, shared: { makings?: Makings; edit?: string; robots?: Drawn["robots"]; paid?: Drawn["paid"]; refusal?: (name: string) => Promise<string | null> } = {}) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy({ user: ME, accounts: [ME, "bob2", "carol3", "dave4"], ...options });
    if (!hooks.making || !hooks.watchShared) throw new Error("the dummy makes no account, or lists none");
    if (shared.refusal) hooks.making.refusal = shared.refusal;
    const makings = shared.makings ?? makingsOf(hooks.making.create);
    const left = { times: 0 };
    const mounted = mountMaking(root, hooks as typeof hooks & MakingHooks, makings, { list: "#", leave: () => void left.times++, separate: "#separate" }, shared.edit, { robots: shared.robots, paid: shared.paid });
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
    const submit = async () => {
        q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
    };
    const add = async (person: string) => {
        if (!q("#add-owner")) await press("#more-owners");
        type("#add-owner", person);
        await press("#add");
    };
    const people = () => [...root.querySelectorAll<HTMLElement>("#owners [data-owner]")].map((row) => row.dataset.owner);
    const create = () => q<HTMLButtonElement>("#create")!;
    const asked = () => makings.list().map((one) => `${one.draft.name}${one.refused === null ? "" : `: ${one.refused}`}`);
    return { root, hooks, makings, mounted, left, q, type, press, submit, add, people, create, asked };
};

beforeEach(() => document.body.replaceChildren());

describe("the plain case, an account of the person's own", () => {
    it("is a name and its one owner, the maker: Create account is on with a name that fits", async () => {
        const page = await open();
        // The Owners are there from the start, and the one row is whoever makes it: "You", with no remove.
        expect.soft(page.q("#owners h2")!.textContent).toBe("Owners");
        expect.soft(page.people()).toEqual([ME]);
        expect.soft(page.q('[data-owner="alice1"]')!.textContent).toBe("@alice1You");
        expect.soft(page.q('[data-owner="alice1"] button')).toBeNull();
        expect.soft(page.q("#needed")).toBeNull();
        expect.soft(page.q("#add-owner")).toBeNull();
        // (The way to add another is in that group, and named for what it does.)
        expect.soft([page.q("#more-owners")!.textContent, page.q("#more-owners")!.parentElement!.id]).toEqual(["Add owner", "owners"]);
        expect.soft(page.create().textContent).toBe("Create account");
        expect.soft(page.create().disabled).toBe(true);
        // (Nothing typed: the button is just off, and no line.)
        expect.soft(page.q("#why-off")).toBeNull();
        page.type("#handle", "ourteam12");
        expect.soft(page.create().disabled).toBe(false);
        // (Nothing of it reads as several people's: no number of approvals, no word of approving.)
        expect.soft(page.root.textContent).not.toMatch(/\d of \d|approv/i);
        expect.soft(page.root.querySelectorAll(".primary").length).toBe(1);
    });

    it("asks the hooks once, for the person alone, and leaves for the list at once: before the network answers", async () => {
        const page = await open({ hold: true });
        page.type("#handle", "ourteam12");
        await page.submit();
        expect.soft(page.hooks.calls).toEqual(["create ourteam12 [alice1] 1"]);
        expect.soft(page.left.times).toBe(1);
        expect.soft(page.asked()).toEqual(["ourteam12"]);
        page.hooks.confirm();
        await settle();
        expect.soft(page.asked()).toEqual([]);
        expect.soft(page.hooks.calls).toEqual(["create ourteam12 [alice1] 1"]);
    });

    it("does not leave, and asks nothing, while Create account is off", async () => {
        const page = await open();
        page.type("#handle", "team");
        await page.submit();
        expect.soft(page.hooks.calls).toEqual([]);
        expect.soft(page.left.times).toBe(0);
    });

    it("lets another be started while one is on its way; only the name that is on its way is not asked for again", async () => {
        const first = await open({ hold: true });
        first.type("#handle", "ourteam12");
        await first.submit();
        const again = await open({ hold: true }, { makings: first.makings });
        again.type("#handle", "gift-box-3");
        expect.soft(again.create().disabled).toBe(false);
        expect.soft(again.q("#why-off")).toBeNull();
        again.type("#handle", "ourteam12");
        expect.soft(again.create().disabled).toBe(true);
        expect.soft(again.q("#why-off")!.textContent).toBe("@ourteam12 is being created.");
        again.type("#handle", "gift-box-3");
        await again.submit();
        expect.soft(again.asked()).toEqual(["ourteam12", "gift-box-3"]);
        expect.soft(again.left.times).toBe(1);
    });
});

describe("what is typed", () => {
    it("is made a name as it is typed, the account's and a person's: nothing is the person's to fix", async () => {
        const page = await open();
        page.type("#handle", "Our Team 12!");
        expect.soft(page.q<HTMLInputElement>("#handle")!.value).toBe("our-team-12");
        await page.press("#more-owners");
        page.type("#add-owner", "@BOB2");
        expect.soft(page.q<HTMLInputElement>("#add-owner")!.value).toBe("bob2");
    });

    it("leaves the caret where the person is when what they typed or pasted is changed under them, and never sends them to the end", async () => {
        const page = await open();
        /** The field holds `value` with the caret after its first `caret` characters, as after a key or a paste there. */
        const typedAt = (selector: string, value: string, caret: number) => {
            const input = page.q<HTMLInputElement>(selector)!;
            input.value = value;
            input.setSelectionRange(caret, caret);
            input.dispatchEvent(new Event("input", { bubbles: true }));
            return [input.value, input.selectionStart];
        };
        // A capital typed in the middle is its small letter, and the next key lands after it.
        expect.soft(typedAt("#handle", "reNt-fund", 3)).toEqual(["rent-fund", 3]);
        // A character no name has is not taken: the caret is where it was before the key.
        expect.soft(typedAt("#handle", "rent!-fund", 5)).toEqual(["rent-fund", 4]);
        // Pasted into the middle, with capitals, a space and a sign: cleaned the same way, the caret after what was pasted.
        expect.soft(typedAt("#handle", "rent-My Club!fund", 13)).toEqual(["rent-my-clubfund", 12]);
        // (What needs no change is left as it is, the caret too.)
        expect.soft(typedAt("#handle", "rent-fund", 2)).toEqual(["rent-fund", 2]);
        await page.press("#more-owners");
        expect.soft(typedAt("#add-owner", "bOb2x", 2)).toEqual(["bob2x", 2]);
    });

    it("takes nothing past the longest a name may be: the field says its longest itself, and what is pasted is cut there", async () => {
        const page = await open({ rule: { ...SAMPLE_RULE, min: 1 } });
        expect.soft(page.q<HTMLInputElement>("#handle")!.maxLength).toBe(24);
        page.type("#handle", "a-name-of-twenty-five-chr");
        expect.soft(page.q<HTMLInputElement>("#handle")!.value).toBe("a-name-of-twenty-five-ch");
        expect.soft([page.create().disabled, page.q("#why-off")]).toEqual([false, null]);
    });
});

describe("why Create account is off", () => {
    it("is said at the button, in one line it is described by, where the name lacks something", async () => {
        const page = await open();
        page.type("#handle", "team");
        expect.soft(page.create().disabled).toBe(true);
        expect.soft(page.q("#why-off")!.textContent).toBe("Name too short: 8 characters at least");
        // (Said once: no other line on the form says what the name lacks.)
        expect.soft(page.root.querySelectorAll('[role="status"], [role="alert"]').length).toBe(1);
        expect.soft(page.create().getAttribute("aria-describedby")).toBe("why-off");
        // (The line is right above the button: nothing stands between them.)
        expect.soft(page.q("#why-off")!.nextElementSibling).toBe(page.create());
        page.type("#handle", "ourteam12");
        expect.soft(page.q("#why-off")).toBeNull();
        expect.soft(page.create().disabled).toBe(false);
        expect.soft(page.create().getAttribute("aria-describedby")).toBeNull();
    });

    it("is said in a line where the person has an account of that name already", async () => {
        const page = await open({ groups: [SAVINGS] });
        page.type("#handle", "savings22");
        expect.soft(page.create().disabled).toBe(true);
        expect.soft(page.q("#why-off")!.textContent).toBe("You already have @savings22.");
        expect.soft(page.create().getAttribute("aria-describedby")).toBe("why-off");
        page.type("#handle", "savings23");
        expect.soft(page.create().disabled).toBe(false);
        expect.soft(page.q("#why-off")).toBeNull();
    });

    it("is said in a line where the name is that of somebody added", async () => {
        const page = await open();
        page.type("#handle", "carol-three");
        await page.add("carol-three");
        expect.soft(page.create().disabled).toBe(true);
        expect.soft(page.q("#why-off")!.textContent).toBe("@carol-three is taken.");
    });

    it("is said in a line where somebody is typed and not added: the account is not made without them", async () => {
        const page = await open();
        page.type("#handle", "ourteam12");
        await page.press("#more-owners");
        page.type("#add-owner", "bob2");
        expect.soft(page.create().disabled).toBe(true);
        expect.soft(page.q("#why-off")!.textContent).toBe("@bob2 is not added yet.");
        await page.press("#add");
        expect.soft(page.people()).toEqual([ME, "bob2"]);
        expect.soft(page.create().disabled).toBe(false);
        expect.soft(page.q("#why-off")).toBeNull();
    });
});

describe("a name that would be refused before anything is asked of the network", () => {
    /** As hooks that make no account of a long name yet answer: their own sentence for such a name, and nothing for another. */
    const words = (name: string) => `An account cannot be named ${name} yet. Try a shorter or simpler name.`;
    const refusal = (name: string) => (name.length > 10 ? words(name) : null);
    const state = (page: Awaited<ReturnType<typeof open>>) => [page.create().disabled, page.q("#why-off")?.textContent ?? null];

    it("puts Create account off once the hooks have said so, with the hooks' own sentence at the button, which the button is described by; a name they refuse nothing of leaves it on", async () => {
        const names: string[] = [];
        const page = await open({ refusal: (name) => (names.push(name), refusal(name)) });
        page.type("#handle", "our-team-fund");
        // (Not answered yet: the page does not know, and puts nothing off for what it does not know.)
        expect.soft(state(page)).toEqual([false, null]);
        await settle();
        expect.soft(state(page)).toEqual([true, words("our-team-fund")]);
        expect.soft([page.q("#why-off")!.dataset.why, page.q("#why-off")!.getAttribute("role"), page.create().getAttribute("aria-describedby")]).toEqual(["refused", "status", "why-off"]);
        // (Right above the button, and said once.)
        expect.soft(page.q("#why-off")!.nextElementSibling).toBe(page.create());
        expect.soft(page.root.querySelectorAll('[role="status"], [role="alert"]').length).toBe(1);
        expect.soft(notAPersonsWord(wordsDrawn(page.root))).toBe("");
        // A press makes nothing, and the person stays on the form.
        await page.submit();
        expect.soft([page.hooks.calls, page.left.times]).toEqual([[], 0]);
        // Another name: what was said of the first is not said of this one, before its own answer or after.
        page.type("#handle", "ourteam12");
        expect.soft(state(page)).toEqual([false, null]);
        await settle();
        expect.soft(state(page)).toEqual([false, null]);
        expect.soft(names).toEqual(["our-team-fund", "ourteam12"]);
        await page.submit();
        expect.soft([page.hooks.calls, page.left.times]).toEqual([[`create ourteam12 [${ME}] 1`], 1]);
    });

    it("is asked of a name that keeps to the rule only, once for a name; an answer for a name that is no longer the one typed is not taken", async () => {
        const calls: { name: string; answer(words: string | null): void }[] = [];
        const page = await open({}, { refusal: (name) => new Promise((answer) => void calls.push({ name, answer })) });
        // (Too short, and one that ends in a hyphen: what such a name lacks is the form's own to say.)
        page.type("#handle", "team");
        page.type("#handle", "our-team-fund-");
        expect.soft(calls.map((one) => one.name)).toEqual([]);
        expect.soft(page.q("#why-off")!.dataset.why).toBe("name");
        page.type("#handle", "ourteam12");
        page.type("#handle", "our-team-fund");
        expect.soft(calls.map((one) => one.name)).toEqual(["ourteam12", "our-team-fund"]);
        calls[1].answer(words("our-team-fund"));
        await settle();
        expect.soft(state(page)).toEqual([true, words("our-team-fund")]);
        // The first one's answer arrives late: it is not this name's, and what is known of this one stays.
        calls[0].answer(null);
        await settle();
        expect.soft(state(page)).toEqual([true, words("our-team-fund")]);
        // (The same name again, as it is pasted over itself: what is known of it is not asked for again.)
        page.type("#handle", "our-team-fund");
        expect.soft(calls.length).toBe(2);
        // And the other way: a refusal that arrives for a name no longer typed is not said of the one that is.
        page.type("#handle", "our-team-funds");
        page.type("#handle", "ourteam13");
        calls[2].answer(words("our-team-funds"));
        await settle();
        expect.soft([calls.map((one) => one.name).slice(2), state(page)]).toEqual([["our-team-funds", "ourteam13"], [false, null]]);
    });

    it("leaves Create account on where the answer could not be had: the page does not know, nothing is said and nothing is thrown", async () => {
        // (What nobody took of a promise that failed is told to the process: heard here.)
        const thrown: string[] = [];
        const heard = (reason: unknown) => void thrown.push(String(reason));
        process.on("unhandledRejection", heard);
        const page = await open({}, { refusal: () => Promise.reject(new Error("the answer was lost")) });
        page.type("#handle", "our-team-fund");
        await settle();
        process.off("unhandledRejection", heard);
        expect.soft(thrown).toEqual([]);
        expect.soft(state(page)).toEqual([false, null]);
        expect.soft(page.root.textContent).not.toMatch(/lost/);
    });

    it("is asked of the name a form opens with (Edit) as soon as the rule it must keep to is known", async () => {
        const first = await open({ hold: true });
        first.makings.start({ name: "our-team-fund", people: [ME], needed: 1 });
        first.hooks.refuse(words("our-team-fund"));
        await settle();
        const names: string[] = [];
        const page = await open({ refusal: (name) => (names.push(name), refusal(name)) }, { makings: first.makings, edit: "our-team-fund" });
        expect.soft(names).toEqual(["our-team-fund"]);
        expect.soft(state(page)).toEqual([true, words("our-team-fund")]);
    });

    it("is not asked, and puts nothing off, where the hooks cannot say it", async () => {
        const page = await open();
        page.type("#handle", "our-team-fund");
        await settle();
        expect.soft(state(page)).toEqual([false, null]);
    });

    it("is not drawn on a form that was taken away, when the answer arrives late", async () => {
        const calls: { name: string; answer(words: string | null): void }[] = [];
        const page = await open({}, { refusal: (name) => new Promise((answer) => void calls.push({ name, answer })) });
        page.type("#handle", "our-team-fund");
        page.mounted.stop();
        const before = page.root.innerHTML;
        calls[0].answer(words("our-team-fund"));
        await settle();
        expect.soft(page.root.innerHTML).toBe(before);
    });
});

describe("what a name costs", () => {
    it("is shown at the name and changes with each key: the figure with its commas, the token by its coin and its name", async () => {
        const page = await open({ quote: priced });
        expect.soft(page.q("#price")).toBeNull();
        const figures: (string | null | undefined)[] = [];
        for (const typed of ["o", "ou", "our", "ourteam", "ourteam1", "ourteam12"]) {
            page.type("#handle", typed);
            figures.push(page.q("#price-figure")?.textContent);
        }
        expect.soft(figures).toEqual(["100,000,000", "10,000,000", "1,000,000", "100", "10", "1"]);
        expect.soft(page.q("#price .cost")!.textContent).toBe("Price 1 psi");
        expect.soft(page.q<HTMLImageElement>("#price img.coin")!.getAttribute("src")).toBe(PSI.coin);
        // (Cleared, there is no name to price.)
        page.type("#handle", "");
        expect.soft(page.q("#price")).toBeNull();
    });

    it("puts Create account off where it is more than the person has, and says what they have at the button", async () => {
        const page = await open({ quote: priced, funds: psi(5) });
        page.type("#handle", "ourteam1");
        expect.soft(page.q("#price-figure")!.textContent).toBe("10");
        expect.soft(page.q("#price")!.dataset.short).toBe("true");
        expect.soft([page.q("#why-off")!.textContent, page.q("#why-off")!.dataset.why]).toEqual(["You have 5 psi", "price"]);
        expect.soft(page.create().disabled).toBe(true);
        expect.soft(page.create().getAttribute("aria-describedby")).toBe("why-off");
        // A longer name, which they can pay.
        page.type("#handle", "ourteam12");
        expect.soft(page.q("#price")!.dataset.short).toBe("false");
        expect.soft(page.q("#why-off")).toBeNull();
        expect.soft(page.create().disabled).toBe(false);
        // And the short one again, once they have enough: as what they have changes.
        page.type("#handle", "ourteam1");
        expect.soft(page.create().disabled).toBe(true);
        page.hooks.has(psi(10));
        expect.soft(page.q("#why-off")).toBeNull();
        expect.soft(page.create().disabled).toBe(false);
    });

    it("is shown, red where the person cannot pay it, also for a name the rule does not take: the line at the button is the name's", async () => {
        const page = await open({ quote: priced, funds: psi(5) });
        page.type("#handle", "team");
        expect.soft([page.q("#price-figure")!.textContent, page.q("#price")!.dataset.short]).toEqual(["100,000", "true"]);
        expect.soft(page.q("#why-off")!.textContent).toBe("Name too short: 8 characters at least");
        expect.soft(page.create().disabled).toBe(true);
    });

    it("puts nothing off where what the person has is not known, and shows no price where names have none", async () => {
        const unknown = await open({ quote: priced });
        unknown.type("#handle", "ourteam1");
        expect.soft(unknown.q("#price-figure")!.textContent).toBe("10");
        expect.soft(unknown.q("#price")!.dataset.short).toBe("false");
        expect.soft(unknown.create().disabled).toBe(false);
        const free = await open();
        free.type("#handle", "ourteam1");
        expect.soft(free.q("#price")).toBeNull();
        expect.soft(free.create().disabled).toBe(false);
    });

    it("keeps the last figure, marked, until the name as it stands is answered for, and takes no answer for a name no longer typed", async () => {
        // (Hooks that answer when the test says: as a plugin that asks the network.)
        const asked: { name: string; answer: (item: Live<NameQuote>) => void }[] = [];
        const page = await open();
        const hooks = { ...page.hooks, making: { ...page.hooks.making!, watchQuote: (name: string, answer: (item: Live<NameQuote>) => void) => (asked.push({ name, answer }), () => {}) } };
        page.mounted.stop();
        mountMaking(page.root, hooks as typeof hooks & MakingHooks, page.makings, { list: "#", leave: () => {} });
        await settle();
        const answer = (name: string) => asked.filter((one) => one.name === name).forEach((one) => one.answer({ pending: false, followed: true, data: priced(name) }));
        page.type("#handle", "ourteam1");
        expect.soft(page.q("#price")).toBeNull();
        answer("ourteam1");
        expect.soft([page.q("#price-figure")!.textContent, page.q("#price")!.getAttribute("aria-busy")]).toEqual(["10", "false"]);
        page.type("#handle", "ourteam12");
        expect.soft([page.q("#price-figure")!.textContent, page.q("#price")!.getAttribute("aria-busy")]).toEqual(["10", "true"]);
        // (A late answer for the name that was typed before changes nothing.)
        asked[0].answer({ pending: false, followed: true, data: { total: psi(777) } });
        expect.soft(page.q("#price-figure")!.textContent).toBe("10");
        answer("ourteam12");
        expect.soft([page.q("#price-figure")!.textContent, page.q("#price")!.getAttribute("aria-busy")]).toEqual(["1", "false"]);
    });

    it("is written with its thousands commas, and no zeros after the last digit that says something", () => {
        expect.soft([psi(1_000_000), psi(138_950), psi(2_683), psi(373), psi(51.8), psi(7.2), psi(1), psi(0.05), psi(1_234_567.8901), psi(999), psi(1_000)].map(figure)).toEqual(["1,000,000", "138,950", "2,683", "373", "51.8", "7.2", "1", "0.05", "1,234,567.8901", "999", "1,000"]);
        expect.soft(figure({ units: 1234567, precision: 0, token: PSI })).toBe("1,234,567");
        expect.soft(figure({ units: 1005, precision: 1, token: PSI })).toBe("100.5");
        expect.soft(said(psi(2_683.5))).toBe("2,683.5 psi");
    });

    it("is more than the person has only where both are known, whatever digits each is said to", () => {
        expect.soft(lacks(psi(10), psi(5))).toBe(true);
        expect.soft(lacks(psi(5), psi(5))).toBe(false);
        expect.soft(lacks(psi(5), psi(10))).toBe(false);
        expect.soft(lacks(psi(10, 1), psi(9.9999, 4))).toBe(true);
        expect.soft(lacks(psi(10, 4), psi(10, 1))).toBe(false);
        expect.soft([lacks(null, psi(5)), lacks(psi(10), null)]).toEqual([false, false]);
    });
});

describe("the people", () => {
    it("are folded away until somebody is added, there with the approvals needed once somebody is, and folded away again with the last of them removed", async () => {
        const page = await open();
        page.type("#handle", "ourteam12");
        await page.press("#more-owners");
        // (The field to add somebody, and nothing else of people yet.)
        expect.soft(page.q("#add-owner")).not.toBeNull();
        expect.soft([page.people(), page.q("#needed"), page.q("#more-owners")]).toEqual([[ME], null, null]);
        await page.add("bob2");
        // (Somebody added is the next row of the same list, of the same kind, with a remove.)
        expect.soft(page.people()).toEqual([ME, "bob2"]);
        expect.soft([page.q('[data-owner="bob2"]')!.className, page.q('[data-owner="bob2"]')!.parentElement]).toEqual([page.q('[data-owner="alice1"]')!.className, page.q('[data-owner="alice1"]')!.parentElement]);
        expect.soft(page.q('[data-owner="bob2"] button')!.getAttribute("aria-label")).toBe("Remove @bob2");
        expect.soft(page.q("#needed")!.parentElement!.id).toBe("owners");
        expect.soft(page.q('[data-owner="alice1"]')!.textContent).toContain("You");
        expect.soft(page.q("#needed-count")!.textContent).toBe("2 of 2");
        await page.add("carol3");
        expect.soft(page.people()).toEqual([ME, "bob2", "carol3"]);
        expect.soft(page.q("#needed-count")!.textContent).toBe("2 of 3");
        // Whoever makes it is in it: theirs is the one row with no remove.
        expect.soft(page.q('[data-owner="alice1"] button')).toBeNull();
        await page.press('[data-owner="carol3"] button');
        expect.soft(page.q("#needed-count")!.textContent).toBe("2 of 2");
        await page.press('[data-owner="bob2"] button');
        expect.soft([page.people(), page.q("#needed"), page.q("#add-owner")]).toEqual([[ME], null, null]);
        expect.soft(page.q("#more-owners")).not.toBeNull();
        expect.soft(page.create().disabled).toBe(false);
        await page.submit();
        expect.soft(page.hooks.calls).toEqual(["create ourteam12 [alice1] 1"]);
    });

    it("are asked for as they stand, with the number chosen, kept between 1 and the people there are", async () => {
        const page = await open();
        page.type("#handle", "ourteam12");
        await page.add("bob2");
        await page.add("carol3");
        await page.add("Bob2");
        expect.soft(page.people()).toEqual([ME, "bob2", "carol3"]);
        await page.press("#more");
        expect.soft(page.q("#needed-count")!.textContent).toBe("3 of 3");
        expect.soft(page.q<HTMLButtonElement>("#more")!.disabled).toBe(true);
        await page.submit();
        expect.soft(page.hooks.calls).toEqual(["create ourteam12 [alice1 bob2 carol3] 3"]);
    });

    it("are added on Enter in their own field, and that is not the form's press", async () => {
        const page = await open();
        page.type("#handle", "ourteam12");
        await page.press("#more-owners");
        page.type("#add-owner", "bob2");
        page.q("#add-owner")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
        await settle();
        expect.soft(page.people()).toEqual([ME, "bob2"]);
        expect.soft(page.hooks.calls).toEqual([]);
    });
});

describe("what the page keeps of the accounts it was asked to make", () => {
    it("is the refused one, where it was, with the network's words and not the kind they travel with; the person takes it off", async () => {
        const page = await open({ accounts: [ME, "cafe-club6"] });
        const told: number[] = [];
        page.makings.watch(() => told.push(page.makings.list().length));
        page.makings.start({ name: "cafe-club6", people: [ME], needed: 1 });
        expect.soft(page.asked()).toEqual(["cafe-club6"]);
        await settle();
        expect.soft(page.asked()).toEqual(["cafe-club6: The name cafe-club6 is already taken. Choose another."]);
        page.makings.remove("cafe-club6");
        expect.soft(page.asked()).toEqual([]);
        // (Its watchers are told at each change: asked, refused, taken off.)
        expect.soft(told).toEqual([1, 1, 0]);
    });

    it("is not asked of the network twice for a name that is on its way", async () => {
        const page = await open({ hold: true });
        page.makings.start({ name: "ourteam12", people: [ME], needed: 1 });
        page.makings.start({ name: "ourteam12", people: [ME, "bob2"], needed: 2 });
        expect.soft(page.hooks.calls).toEqual(["create ourteam12 [alice1] 1"]);
        expect.soft(page.asked()).toEqual(["ourteam12"]);
    });

    it("opens a refused one in the form as it was asked for; sent again, changed, it takes the refused one's place", async () => {
        const first = await open({ hold: true });
        first.makings.start({ name: "trip-fund8", people: [ME], needed: 1 });
        first.makings.start({ name: "cafe-club6", people: [ME, "bob2"], needed: 2 });
        first.makings.start({ name: "gift-box-3", people: [ME], needed: 1 });
        // (The network has the first, and refuses the second.)
        first.hooks.confirm();
        first.hooks.refuse("chain: The name cafe-club6 is already taken. Choose another.");
        await settle();
        expect.soft(first.asked()).toEqual(["cafe-club6: The name cafe-club6 is already taken. Choose another.", "gift-box-3"]);
        const page = await open({}, { makings: first.makings, edit: "cafe-club6" });
        expect.soft(page.q<HTMLInputElement>("#handle")!.value).toBe("cafe-club6");
        expect.soft(page.people()).toEqual([ME, "bob2"]);
        expect.soft(page.q("#needed-count")!.textContent).toBe("2 of 2");
        page.type("#handle", "cafe-club7");
        await page.submit();
        expect.soft(page.asked()).toEqual(["cafe-club7", "gift-box-3"]);
        expect.soft(page.left.times).toBe(1);
    });
});

describe("the image beside the name", () => {
    const IMAGE = `#${NAME_IMAGE.id}`;
    /** What the library draws for `name` at the form's size: that account's image (its rim, and the robot where it is handed the parts), or the empty place. */
    const imageOf = (name: string, robots?: RobotParts) => namePreviewOf(name, { size: NAME_IMAGE.size, robots });
    /** Markup as a place holds it once it is drawn there: read back from the same kind of place. */
    const drawnAs = (markup: string) => {
        const place = document.createElement("span");
        place.innerHTML = markup;
        return place.innerHTML;
    };

    it("has its place from the start, beside the field: empty with nothing typed, and with no caption", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        const place = page.q(IMAGE)!;
        // (Beside the field, in the form itself: the place, then the field.)
        expect.soft([place.parentElement!.id, place.nextElementSibling]).toEqual(["new-account", page.q("label.name-field")]);
        // (No account's image for no name: the empty place, and no robot of "".)
        expect.soft(place.innerHTML).toBe(drawnAs(imageOf("")));
        expect.soft(place.textContent).toBe("");
        // (One picture at the name, and no other drawing above it.)
        expect.soft(page.root.querySelectorAll("#new-account .hero, #new-account svg.big").length).toBe(0);
    });

    it("is the image of the name as the field holds it, drawn anew at each key: of the name kept to the rule, never of what was typed", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        const seen: string[] = [];
        for (const typed of ["R", "Re", "Ren", "Rent", "Rent ", "Rent F"]) {
            page.type("#handle", typed);
            seen.push(page.q(IMAGE)!.innerHTML);
        }
        expect.soft(seen).toEqual(["r", "re", "ren", "rent", "rent-", "rent-f"].map((name) => drawnAs(imageOf(name, ROBOT_PARTS))));
        expect.soft(new Set(seen).size).toBe(6);
        // (The name taken out again: the empty place, and not the last image.)
        page.type("#handle", "");
        expect.soft(page.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("")));
    });

    it("is the rim alone where the build hands over no robots' parts; with the promise of them, the rim at once and the robot once they are there", async () => {
        const plain = await open();
        plain.type("#handle", "rent-fund");
        expect.soft(plain.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("rent-fund")));
        let arrive = (_parts: RobotParts) => {};
        const later = await open({}, { robots: new Promise<RobotParts>((done) => (arrive = done)) });
        later.type("#handle", "rent-fund");
        expect.soft(later.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("rent-fund")));
        arrive(ROBOT_PARTS);
        await settle();
        expect.soft(later.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("rent-fund", ROBOT_PARTS)));
        // (The two are not one drawing: the robot is something to see.)
        expect.soft(drawnAs(imageOf("rent-fund", ROBOT_PARTS))).not.toBe(drawnAs(imageOf("rent-fund")));
    });

    it("stays with the name as the form is drawn anew, and goes on at each key; a form that opens with a name opens with its image", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        page.type("#handle", "rent-fund");
        await page.add("bob2");
        expect.soft(page.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("rent-fund", ROBOT_PARTS)));
        page.type("#handle", "rent-fund-9");
        expect.soft(page.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("rent-fund-9", ROBOT_PARTS)));
        expect.soft(page.root.querySelectorAll(IMAGE).length).toBe(1);
        // A refused one opened again: the form has its name, and the image of that name, as it opens.
        const refused = await open({ hold: true }, { robots: ROBOT_PARTS });
        refused.makings.start({ name: "cafe-club6", people: [ME], needed: 1 });
        refused.hooks.refuse("The name cafe-club6 is already taken. Choose another.");
        await settle();
        const again = await open({}, { makings: refused.makings, edit: "cafe-club6", robots: ROBOT_PARTS });
        expect.soft(again.q<HTMLInputElement>("#handle")!.value).toBe("cafe-club6");
        expect.soft(again.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("cafe-club6", ROBOT_PARTS)));
    });

    it("is drawn no more once the form is taken away", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        page.type("#handle", "rent-fund");
        page.mounted.stop();
        // (What was the form's field is typed into still: nothing draws for it.)
        page.type("#handle", "rent-fund-9");
        expect.soft(page.q(IMAGE)!.innerHTML).toBe(drawnAs(imageOf("rent-fund", ROBOT_PARTS)));
    });
});

describe("the owners' faces", () => {
    /** Markup as an element holds it once it is placed there. */
    const drawnAs = (markup: string) => {
        const place = document.createElement("span");
        place.innerHTML = markup;
        return place.innerHTML;
    };
    /** The image the library draws for `account` at a row's size: with the robots' parts, or its rim alone. */
    const image = (account: string, robots?: RobotParts) => drawnAs(personCoin(account, { size: 44, robots }).svg);
    const faces = (page: Awaited<ReturnType<typeof open>>) => [...page.root.querySelectorAll<HTMLElement>("#owners [data-owner]")].map((row) => [row.dataset.owner, row.firstElementChild!.className, row.firstElementChild!.innerHTML, row.firstElementChild!.textContent]);

    it("are the owners' own images, the maker's and each added one's: the image every page draws for that account, no letter, and nothing said to somebody who hears the page", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        expect.soft(faces(page)).toEqual([[ME, "avatar large image", image(ME, ROBOT_PARTS), ""]]);
        // (An owner's face is their image and not the new account's: a name is typed first, and the owners are drawn with it there.)
        page.type("#handle", "ourteam12");
        await page.add("bob2");
        await page.add("carol3");
        expect.soft(faces(page)).toEqual([ME, "bob2", "carol3"].map((person) => [person, "avatar large image", image(person, ROBOT_PARTS), ""]));
        expect.soft(new Set(faces(page).map((face) => face[2])).size).toBe(3);
        expect.soft([...page.root.querySelectorAll("#owners .avatar")].map((face) => face.getAttribute("aria-hidden"))).toEqual(["true", "true", "true"]);
    });

    it("are their rims alone where the build hands over no robots' parts", async () => {
        const page = await open();
        await page.add("bob2");
        expect.soft(faces(page).map((face) => face[2])).toEqual([image(ME), image("bob2")]);
        expect.soft(image(ME).includes("<g transform=")).toBe(false);
    });

    it("with the parts only promised are rims at once and get their robots when the parts are here, in place: the form is not drawn anew, and what is typed stays where the person is", async () => {
        let arrive: (parts: RobotParts) => void = () => {};
        const page = await open({}, { robots: new Promise<RobotParts>((done) => (arrive = done)) });
        await page.add("bob2");
        const [form, field, row] = [page.q("#new-account")!, page.q<HTMLInputElement>("#add-owner")!, page.q('[data-owner="bob2"]')!];
        page.type("#add-owner", "car");
        field.focus();
        field.setSelectionRange(1, 1);
        expect.soft(faces(page).map((face) => face[2])).toEqual([image(ME), image("bob2")]);
        arrive(ROBOT_PARTS);
        await settle();
        expect.soft(faces(page).map((face) => face[2])).toEqual([image(ME, ROBOT_PARTS), image("bob2", ROBOT_PARTS)]);
        expect.soft([page.q("#new-account") === form, page.q('[data-owner="bob2"]') === row, page.q("#add-owner") === field, field.value, document.activeElement === field, field.selectionStart]).toEqual([true, true, true, "car", true, 1]);
        // Somebody added after they arrived has their robot from the start.
        await page.add("carol3");
        expect.soft(faces(page).map((face) => face[2])).toEqual([ME, "bob2", "carol3"].map((person) => image(person, ROBOT_PARTS)));
    });
});

describe("the guide the image opens", () => {
    const IMAGE = `#${NAME_IMAGE.id}`;
    const GUIDE = `#${IMAGE_GUIDE_AT.id}`;
    const drawnAs = (markup: string) => {
        const place = document.createElement("span");
        place.innerHTML = markup;
        return place.innerHTML;
    };
    /** An example's image as the library draws it at the guide's size. */
    const shown = (image: GuideImage, robots?: RobotParts) => drawnAs(personCoin(image.account, { size: IMAGE_GUIDE_AT.size, picture: image.picture ? GUIDE_PICTURE : undefined, rim: image.rim, robots }).svg);
    const images = (guide: HTMLElement) => [...guide.querySelectorAll<HTMLElement>("[data-shows]")].map((row) => [...row.querySelectorAll(".guide-image")].map((image) => image.innerHTML));

    it("is one press from the image, which says so: a button whose tip and whose name are the guide's question; the press is not the form's", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        page.type("#handle", "rent-fund");
        const image = page.q<HTMLButtonElement>(IMAGE)!;
        expect.soft([image.tagName, image.type, image.title, image.getAttribute("aria-label"), image.getAttribute("aria-haspopup")]).toEqual(["BUTTON", "button", IMAGE_GUIDE.title, IMAGE_GUIDE.title, "dialog"]);
        expect.soft(page.q(GUIDE)).toBeNull();
        await page.press(IMAGE);
        const guide = page.q<HTMLDialogElement>(GUIDE)!;
        expect.soft([guide.tagName, guide.open, guide.getAttribute("aria-labelledby"), page.q(`#${IMAGE_GUIDE_AT.title}`)?.textContent]).toEqual(["DIALOG", true, IMAGE_GUIDE_AT.title, IMAGE_GUIDE.title]);
        expect.soft([page.asked(), page.left.times, page.q<HTMLInputElement>("#handle")!.value]).toEqual([[], 0, "rent-fund"]);
    });

    it("where a picture of one's own can be paid for shows every example of the library's, each as what it says with its one line, and last the credit for the robots' drawings with the licence's own page", async () => {
        const page = await open({}, { robots: ROBOT_PARTS, paid: true });
        await page.press(IMAGE);
        const guide = page.q<HTMLDialogElement>(GUIDE)!;
        const rows = [...guide.querySelectorAll<HTMLElement>("[data-shows]")];
        expect.soft(rows.map((row) => [row.dataset.shows, row.querySelector("p")?.textContent, [...row.querySelectorAll(".called")].map((called) => called.textContent), row.querySelectorAll(".then").length])).toEqual(
            IMAGE_GUIDE.examples.map((one) => [one.id, one.line, one.images.filter((image) => image.called).map((image) => image.called), one.becomes ? 1 : 0]),
        );
        expect.soft(images(guide)).toEqual(IMAGE_GUIDE.examples.map((one) => one.images.map((image) => shown(image, ROBOT_PARTS))));
        const credit = guide.querySelector<HTMLElement>(`#${IMAGE_GUIDE_AT.credit}`)!;
        expect.soft(credit.textContent).toBe(robotCredit());
        expect.soft(guide.lastElementChild).toBe(credit);
        expect.soft([...credit.querySelectorAll("a")].map((link) => [link.getAttribute("href"), link.textContent, link.getAttribute("target"), link.getAttribute("rel")])).toEqual([[ROBOT_CREDIT.licence.href, ROBOT_CREDIT.licence.words, "_blank", "noopener noreferrer"]]);
        expect.soft(notAPersonsWord(wordsDrawn(page.root))).toBe("");
    });

    it("says only what is so on the network: where nothing is said of pictures being paid for, or a no, it has exactly the examples that need nothing, and the credit all the same", async () => {
        const free = IMAGE_GUIDE.examples.filter((one) => one.needs === undefined);
        // (Some of the library's examples need something of the network and some nothing: so this is a comparison of something.)
        expect.soft([free.length > 0, free.length < IMAGE_GUIDE.examples.length]).toEqual([true, true]);
        // (Only a plain yes is a yes: whatever else a page was handed is a no.)
        for (const paid of [undefined, false, "yes" as unknown as boolean, 1 as unknown as boolean]) {
            const page = await open({}, { robots: ROBOT_PARTS, paid });
            await page.press(IMAGE);
            const guide = page.q<HTMLDialogElement>(GUIDE)!;
            const rows = [...guide.querySelectorAll<HTMLElement>("[data-shows]")];
            expect.soft(rows.map((row) => [row.dataset.shows, row.querySelector("p")?.textContent]), String(paid)).toEqual(free.map((one) => [one.id, one.line]));
            expect.soft(images(guide), String(paid)).toEqual(free.map((one) => one.images.map((image) => shown(image, ROBOT_PARTS))));
            expect.soft([page.q(`#${IMAGE_GUIDE_AT.title}`)?.textContent, page.q(`#${IMAGE_GUIDE_AT.credit}`)?.textContent, guide.lastElementChild?.id], String(paid)).toEqual([IMAGE_GUIDE.title, robotCredit(), IMAGE_GUIDE_AT.credit]);
        }
    });

    it("draws its examples with the robots' parts the form has when it is opened: none, and an image is its rim or its picture alone; promised, with the robots once they are there", async () => {
        const plain = await open({}, { paid: true });
        await plain.press(IMAGE);
        expect.soft(images(plain.q(GUIDE)!)).toEqual(IMAGE_GUIDE.examples.map((one) => one.images.map((image) => shown(image))));
        // (The credit is there all the same: the guide is one, whatever this page could draw.)
        expect.soft(plain.q(`#${IMAGE_GUIDE_AT.credit}`)?.textContent).toBe(robotCredit());
        let arrive = (_parts: RobotParts) => {};
        const later = await open({}, { robots: new Promise<RobotParts>((done) => (arrive = done)), paid: true });
        await later.press(IMAGE);
        expect.soft(images(later.q(GUIDE)!)).toEqual(IMAGE_GUIDE.examples.map((one) => one.images.map((image) => shown(image))));
        await later.press(`#${IMAGE_GUIDE_AT.close}`);
        arrive(ROBOT_PARTS);
        await settle();
        await later.press(IMAGE);
        expect.soft(images(later.q(GUIDE)!)).toEqual(IMAGE_GUIDE.examples.map((one) => one.images.map((image) => shown(image, ROBOT_PARTS))));
        // (A robot is something to see: the two drawings of the robot's example are not one.)
        expect.soft(shown(IMAGE_GUIDE.examples[1].images[0], ROBOT_PARTS)).not.toBe(shown(IMAGE_GUIDE.examples[1].images[0]));
    });

    it("is closed by its “×” and is then gone from the page; opened again it is one and never two; and it goes with the form", async () => {
        const page = await open({}, { robots: ROBOT_PARTS });
        await page.press(IMAGE);
        // (The image again while it is open: still one.)
        await page.press(IMAGE);
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(1);
        await page.press(`#${IMAGE_GUIDE_AT.close}`);
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(0);
        await page.press(IMAGE);
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(1);
        // (As the form is drawn anew, the image is its way still: an owner added, and the guide opens.)
        await page.press(`#${IMAGE_GUIDE_AT.close}`);
        await page.add("bob2");
        await page.press(IMAGE);
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(1);
        // (The guide is of the image it was opened from: a form drawn anew, here with one approval fewer, has none open.)
        await page.press("#fewer");
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(0);
        await page.press(IMAGE);
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(1);
        const image = page.q(IMAGE)!;
        page.mounted.stop();
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(0);
        // (What was the form's image opens nothing any more.)
        image.click();
        expect.soft(page.root.querySelectorAll(GUIDE).length).toBe(0);
    });
});

describe("under the name", () => {
    /** The rule of a name with a market for names: no floor, the longest as it is. */
    const BOUGHT: NameRule = { ...SAMPLE_RULE, min: 1 };
    /** What stands under the name, as it reads. */
    const under = (page: Awaited<ReturnType<typeof open>>) => wordsDrawn(page.q("#handle-facts")!);

    it("no list of what a name must be is drawn, with nothing typed or with a name: only what the name costs, and the “?” beside that", async () => {
        const page = await open({ rule: BOUGHT, quote: priced, funds: psi(100_000) });
        expect.soft(under(page)).toBe("");
        expect.soft(page.root.querySelectorAll("#new-account ul, #new-account li, #new-account .marks").length).toBe(0);
        page.type("#handle", "bobby");
        expect.soft(under(page)).toBe("Price\n10,000\npsi\nAbout the price\n?");
        expect.soft(page.root.querySelectorAll("#new-account ul, #new-account li, #new-account .marks").length).toBe(0);
        // (The field is described by what stands under it.)
        expect.soft(page.q("#handle")!.getAttribute("aria-describedby")).toBe("handle-facts");
    });

    it("a short name the person can pay can be made where names are bought by their length", async () => {
        const page = await open({ rule: BOUGHT, quote: priced, funds: psi(100_000) });
        page.type("#handle", "bobby");
        expect.soft([page.q("#price-figure")!.textContent, page.q("#price")!.dataset.short]).toEqual(["10,000", "false"]);
        expect.soft([page.create().disabled, page.q("#why-off")]).toEqual([false, null]);
        await page.submit();
        expect.soft(page.hooks.calls).toEqual(["create bobby [alice1] 1"]);
    });

    it("keeps a short name off only by its price: red where it stands, and what the person has at the button", async () => {
        const page = await open({ rule: BOUGHT, quote: priced, funds: psi(5) });
        page.type("#handle", "bobby");
        expect.soft([page.q("#price-figure")!.textContent, page.q("#price")!.dataset.short]).toEqual(["10,000", "true"]);
        expect.soft([page.create().disabled, page.q("#why-off")!.textContent, page.q("#why-off")!.dataset.why]).toEqual([true, "You have 5 psi", "price"]);
    });

    it("what the field cannot mend is said at the button, once, and only when it is so: too short where there is a shortest, a hyphen at the end", async () => {
        const page = await open();
        const line = () => page.q("#why-off")?.textContent ?? "";
        expect.soft(line()).toBe("");
        page.type("#handle", "bobby");
        expect.soft([line(), page.create().disabled]).toEqual(["Name too short: 8 characters at least", true]);
        page.type("#handle", "bobby-and-");
        expect.soft([line(), page.create().disabled]).toEqual(["Name cannot end with a hyphen", true]);
        page.type("#handle", "bobby-and-me");
        expect.soft([line(), page.create().disabled]).toEqual(["", false]);
        // (Where no shortest length is the rule, a short name has no such line.)
        const bought = await open({ rule: BOUGHT });
        bought.type("#handle", "bobby");
        expect.soft([bought.q("#why-off"), bought.create().disabled]).toEqual([null, false]);
    });
});

describe("the “?” beside the price", () => {
    /** The guide's lines as they read: each name, and what is said of its price. */
    const lines = (page: Awaited<ReturnType<typeof open>>) => [...page.root.querySelectorAll<HTMLElement>("#price-guide [data-example]")].map((line) => [line.querySelector(".account-name")!.textContent, (line.lastElementChild!.textContent ?? "").trim()]);

    it("is there with the price and only with it: none before a name is typed, none where names have no price", async () => {
        const page = await open({ quote: priced });
        expect.soft(page.q("#price-help")).toBeNull();
        page.type("#handle", "ourteam12");
        const help = page.q("#price-help")!;
        expect.soft([help.tagName, help.getAttribute("aria-label"), help.textContent, help.getAttribute("aria-expanded"), help.getAttribute("aria-controls")]).toEqual(["BUTTON", "About the price", "?", "false", "price-guide"]);
        // (Beside the price: the two are one line.)
        expect.soft(help.parentElement).toBe(page.q("#price")!.parentElement);
        expect.soft(page.q("#price-guide")).toBeNull();
        const free = await open();
        free.type("#handle", "ourteam12");
        expect.soft([free.q("#price"), free.q("#price-help")]).toEqual([null, null]);
    });

    it("opens a small guide: one line, then names dearest first, each with what it costs by the same hooks the field asks; the same press closes it", async () => {
        const page = await open({ quote: priced, funds: psi(5) });
        page.type("#handle", "ourteam12");
        expect.soft(page.hooks.watching()).toBe(4);
        await page.press("#price-help");
        expect.soft(page.q("#price-help")!.getAttribute("aria-expanded")).toBe("true");
        expect.soft(page.q("#price-guide-title")!.textContent).toBe("Shorter, more common names cost more");
        expect.soft(page.q("#price-guide")!.getAttribute("aria-labelledby")).toBe("price-guide-title");
        // (The test's own prices, by the length of a name: the guide has no figure of its own.)
        expect.soft(lines(page)).toEqual([
            ["@house", "10,000 psi"],
            ["@sunshine", "10 psi"],
            ["@kq7xw2zp", "10 psi"],
            ["@x7kq2zvw9jp4", "1 psi"],
        ]);
        expect.soft(page.root.querySelectorAll("#price-guide img.coin").length).toBe(4);
        // (No paragraph: a title and the four lines.)
        expect.soft([page.q("#price-guide")!.children.length, page.root.querySelectorAll("#price-guide p").length]).toEqual([5, 0]);
        // (Each name is asked its price while the guide is open, and no longer.)
        expect.soft(page.hooks.watching()).toBe(8);
        await page.press("#price-help");
        expect.soft([page.q("#price-guide"), page.q("#price-help")!.getAttribute("aria-expanded")]).toEqual([null, "false"]);
        expect.soft(page.hooks.watching()).toBe(4);
    });

    it("stays open as the person types on and keeps their place; with the name taken out it goes with the price; and its watches close with the form", async () => {
        const page = await open({ quote: priced, funds: psi(5) });
        page.type("#handle", "ourteam12");
        page.q("#price-help")!.focus();
        await page.press("#price-help");
        expect.soft(document.activeElement).toBe(page.q("#price-help"));
        page.type("#handle", "ourteam1");
        expect.soft([lines(page).length, page.q("#price-figure")!.textContent, page.q("#price-help")!.getAttribute("aria-expanded")]).toEqual([4, "10", "true"]);
        page.type("#handle", "");
        expect.soft([page.q("#price-guide"), page.q("#price-help"), page.q("#price")]).toEqual([null, null, null]);
        // (The rule of a name, the person's accounts and what they have: nothing is asked its price any more.)
        expect.soft(page.hooks.watching()).toBe(3);
        page.type("#handle", "ourteam12");
        expect.soft(page.q("#price-guide")).toBeNull();
        await page.press("#price-help");
        expect.soft(page.hooks.watching()).toBe(8);
        page.mounted.stop();
        expect.soft(page.hooks.watching()).toBe(0);
    });

    it("lies over the form, so it closes at a press anywhere outside it and at Escape, the person then at the “?” again; not at a press inside it, and not once the form is taken away", async () => {
        const page = await open({ quote: priced, funds: psi(5) });
        page.type("#handle", "ourteam12");
        const pressed = (selector: string) => page.q(selector)!.dispatchEvent(new Event("pointerdown", { bubbles: true }));
        const isOpen = () => [!!page.q("#price-guide"), page.q("#price-help")!.getAttribute("aria-expanded")];
        await page.press("#price-help");
        // Inside it, and on its own “?” (whose press closes it by itself): it stays.
        pressed("#price-guide [data-example]");
        pressed("#price-help");
        expect.soft(isOpen()).toEqual([true, "true"]);
        // Outside it, anywhere on the page: closed, and its names are asked their price no longer.
        pressed("#owners");
        expect.soft(isOpen()).toEqual([false, "false"]);
        expect.soft(page.hooks.watching()).toBe(4);
        // While it is closed a press on the page is not the guide's: nothing under the person is drawn anew.
        const help = page.q("#price-help");
        pressed("#owners");
        expect.soft(page.q("#price-help")).toBe(help);
        // Escape, with the person somewhere else on the page: closed, and they are at the “?”.
        await page.press("#price-help");
        page.q<HTMLInputElement>("#handle")!.focus();
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
        expect.soft(isOpen()).toEqual([true, "true"]);
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        expect.soft(isOpen()).toEqual([false, "false"]);
        expect.soft(document.activeElement).toBe(page.q("#price-help"));
        // The form taken away with the guide open: a press on the page is no longer the form's to hear.
        await page.press("#price-help");
        page.mounted.stop();
        const asked = page.hooks.watching();
        document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        expect.soft([!!page.q("#price-guide"), page.hooks.watching()]).toEqual([true, asked]);
    });

    it("says of a name whose price could not be read that it is not available, and of one not answered yet nothing: never a name that costs nothing, never a line left out", async () => {
        const page = await open({ quote: priced });
        const quoted = page.hooks.making!.watchQuote!;
        let late = (_item: Live<NameQuote>) => {};
        const hooks = {
            ...page.hooks,
            making: {
                ...page.hooks.making!,
                watchQuote: (name: string, answer: (item: Live<NameQuote>) => void) => {
                    if (name !== "sunshine" && name !== "kq7xw2zp") return quoted(name, answer);
                    if (name === "kq7xw2zp") late = answer;
                    answer(name === "sunshine" ? { pending: false, followed: false, error: "The network did not answer." } : { pending: true, followed: false });
                    return () => {};
                },
            },
        };
        page.mounted.stop();
        mountMaking(page.root, hooks as typeof hooks & MakingHooks, page.makings, { list: "#", leave: () => {} });
        await settle();
        page.type("#handle", "ourteam12");
        await page.press("#price-help");
        expect.soft(lines(page)).toEqual([
            ["@house", "10,000 psi"],
            ["@sunshine", "Not available"],
            ["@kq7xw2zp", "…"],
            ["@x7kq2zvw9jp4", "1 psi"],
        ]);
        expect.soft(page.q('#price-guide [data-example="kq7xw2zp"] .cost')!.getAttribute("aria-busy")).toBe("true");
        // (Its answer comes: the line has it, and the person's place is kept.)
        late({ pending: false, followed: true, data: priced("kq7xw2zp") });
        expect.soft(lines(page)[2]).toEqual(["@kq7xw2zp", "10 psi"]);
    });
});

describe("the second way, a separate account", () => {
    it("is a link under the form and not of it: quiet beside the form's one action, never a second one", async () => {
        const page = await open({ separate: { href: "https://invite.example/?for=me" } });
        const link = page.q("#separate-link")!;
        expect.soft([link.tagName, link.textContent, link.getAttribute("href")]).toEqual(["A", "A separate account, with its own passkey", "#separate"]);
        // (After the form's card, outside it: it is another way, not a part of this one.)
        expect.soft([link.previousElementSibling, page.q("#card")!.contains(link)]).toEqual([page.q("#card"), false]);
        expect.soft([...page.root.querySelectorAll(".primary")].map((one) => one.id)).toEqual(["create"]);
        expect.soft(/primary|button/.test(link.className)).toBe(false);
        // (It leads on: the same arrow's head as the page's other links.)
        expect.soft(link.querySelectorAll("svg.chevron").length).toBe(1);
    });

    it("is offered only where the hooks have such a way, and the page a view of it", async () => {
        expect.soft((await open()).q("#separate-link")).toBeNull();
        const root = document.createElement("main");
        document.body.replaceChildren(root);
        const hooks = makeDummy({ user: ME, accounts: [ME], separate: { href: "https://invite.example/?for=me" } });
        mountMaking(root, hooks as typeof hooks & MakingHooks, makingsOf(hooks.making!.create), { list: "#", leave: () => {} });
        await settle();
        expect.soft([root.querySelector("#new-account") === null, root.querySelector("#separate-link")]).toEqual([false, null]);
    });
});

describe("the form's words", () => {
    it("are a person's own, whatever is said at the button: none of the words the people who build it use among themselves", async () => {
        const page = await open({ quote: priced, funds: psi(5), groups: [SAVINGS] });
        const drawn = () => wordsDrawn(page.root);
        const said: string[] = [];
        // Each line the button can have over it, in turn; then two owners, with the approvals needed.
        for (const typed of ["team", "ourteam1", "savings22"]) {
            page.type("#handle", typed);
            said.push(page.q("#why-off")!.textContent ?? "");
            expect.soft(notAPersonsWord(drawn())).toBe("");
        }
        page.type("#handle", "ourteam12");
        // (With the guide at the price open.)
        await page.press("#price-help");
        expect.soft(page.q("#price-guide")).not.toBeNull();
        expect.soft(notAPersonsWord(drawn())).toBe("");
        await page.press("#more-owners");
        page.type("#add-owner", "bob2");
        said.push(page.q("#why-off")!.textContent ?? "");
        expect.soft(notAPersonsWord(drawn())).toBe("");
        await page.press("#add");
        expect.soft(page.q("#needed")).not.toBeNull();
        expect.soft(notAPersonsWord(drawn())).toBe("");
        expect.soft(said).toEqual(["Name too short: 8 characters at least", "You have 5 psi", "You already have @savings22.", "@bob2 is not added yet."]);
    });
});

describe("what the form's fields say to a browser", () => {
    /** Every field drawn that takes text. */
    const fields = (root: ParentNode) => [...root.querySelectorAll<HTMLInputElement>("input, textarea")];
    /** What a manager reads as a field's label: what it is labelled with, its title, the labels that hold it or point at it. */
    const labelsOf = (field: HTMLInputElement): string[] => {
        const said = [field.getAttribute("aria-label"), field.getAttribute("title")];
        for (const label of field.ownerDocument.querySelectorAll("label")) if (label.contains(field) || (field.id && label.getAttribute("for") === field.id)) said.push(label.textContent);
        return said.filter((words): words is string => !!words?.trim());
    };
    /** What is wrong with what the fields say, by the library's own attributes and words: none, for a field that is nobody's sign-in. */
    const loud = (root: ParentNode): string[] =>
        fields(root).flatMap((field) => [
            ...Object.entries(QUIET_ATTRIBUTES).flatMap(([name, value]) => (field.getAttribute(name) === value ? [] : [`${field.id}: ${name} is ${field.getAttribute(name)}`])),
            ...(field.hasAttribute("name") ? [`${field.id}: has a name`] : []),
            ...(field.getAttribute("type") === "text" ? [] : [`${field.id}: is of type ${field.getAttribute("type")}`]),
            ...[field.id, field.placeholder, ...labelsOf(field)].flatMap((words) => (WORDS_A_MANAGER_READS.test(words) ? [`${field.id}: says "${words}"`] : [])),
            ...(field.getAttribute("aria-label")?.trim() ? [] : [`${field.id}: nothing is said to a screen reader`]),
            ...(field.placeholder ? [] : [`${field.id}: no example`]),
        ]);

    it("is nobody's sign-in: what the library has such a field say, no name, an example, and none of a manager's words", async () => {
        const page = await open();
        expect.soft(fields(page.root).map((field) => field.id)).toEqual(["handle"]);
        expect.soft(loud(page.root)).toEqual([]);
        // The field somebody is added in, once it is there; and both with something typed and somebody added.
        await page.press("#more-owners");
        expect.soft(fields(page.root).length).toBe(2);
        expect.soft(loud(page.root)).toEqual([]);
        page.type("#handle", "ourteam12");
        await page.add("bob2");
        expect.soft(fields(page.root).length).toBe(2);
        expect.soft(loud(page.root)).toEqual([]);
        // (The field is found by its label, and described by what stands under it.)
        expect.soft(page.q("label.name-field")!.getAttribute("for")).toBe(page.q("#handle")!.id);
        expect.soft(page.q(`#${page.q("#handle")!.getAttribute("aria-describedby")}`)!.id).toBe("handle-facts");
    });

    it("is left as the account is asked for, and as the form is taken away: a list a browser drew over it goes with the focus", async () => {
        const page = await open({ hold: true });
        page.type("#handle", "ourteam12");
        page.q("#handle")!.focus();
        expect.soft(document.activeElement).toBe(page.q("#handle"));
        await page.submit();
        expect.soft(page.left.times).toBe(1);
        expect.soft(document.activeElement).not.toBe(page.q("#handle"));
        const again = await open();
        again.q("#handle")!.focus();
        again.mounted.stop();
        expect.soft(document.activeElement).not.toBe(again.q("#handle"));
    });
});

describe("the form's watches", () => {
    it("are one of what a name costs however much is typed, and all closed when the form is taken away", async () => {
        const page = await open({ quote: priced, funds: psi(5) });
        for (const typed of ["o", "ou", "our", "ourteam12"]) page.type("#handle", typed);
        // (The rule of a name, the person's accounts, what they have, and what the name as it stands costs.)
        expect.soft(page.hooks.watching()).toBe(4);
        page.mounted.stop();
        expect.soft(page.hooks.watching()).toBe(0);
    });

    it("say that the rule of a name could not be read, with Refresh: never a form that takes any name", async () => {
        const page = await open();
        let reads = 0;
        const rule = (onItem: (item: Live<NameRule>) => void) => {
            if (reads++) return page.hooks.making!.watchRule(onItem);
            onItem({ pending: false, followed: false, error: "The network did not answer." });
            return () => {};
        };
        const hooks = { ...page.hooks, making: { ...page.hooks.making!, watchRule: rule } };
        page.mounted.stop();
        mountMaking(page.root, hooks as typeof hooks & MakingHooks, page.makings, { list: "#", leave: () => {} });
        await settle();
        expect.soft(page.q("#handle")).toBeNull();
        expect.soft(page.q("#unread-rule")!.textContent).toContain("Not available");
        await page.press("#refresh");
        expect.soft(page.q("#handle")).not.toBeNull();
        expect.soft(page.q("#unread-rule")).toBeNull();
    });
});
