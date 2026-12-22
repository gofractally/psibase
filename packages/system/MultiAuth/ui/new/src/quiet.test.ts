// "New shared account", drawn with the dummy hooks in happy-dom: WHAT ITS TEXT FIELDS SAY TO A BROWSER.
//
// The two fields take an account's name and are nobody's sign-in: what the new account is to be called, and
// somebody to add. A password manager decides by guessing: a text field whose id, `name`, placeholder or label has
// a sign-in's word is taken for a sign-in's first field, and the manager lays its list of saved sign-ins over it
// (Safari's iCloud Passwords did, over the same field of "New account").
//
// Everything here is held ON THE DRAWN ELEMENTS, on every screen of the page that has a field, with the library's
// own words and attributes (common-lib `quiet-field.ts`). The list itself is a browser's: no test here claims it.
import { beforeEach, describe, expect, it } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";
import { type DummyOptions, SAMPLE_RULE, type SampleGroup, makeDummy } from "./hooks-dummy";
import { cleanPerson, fits, mount } from "./page";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};

const TREASURY: SampleGroup = { account: "treasury", people: ["alice", "bob", "carol"], needed: 2, approvers: 3, waiting: [{ id: 7, proposer: "bob", reason: "Pay the hosting bill", approvals: 1, needed: 2 }] };
const BOOKCLUB: SampleGroup = { account: "bookclub", people: ["bob", "carol"], invited: ["alice"], needed: 2, approvers: 2, wanted: 2 };

type Field = HTMLInputElement | HTMLTextAreaElement;
/** Every field drawn that takes text. This page has no sign-in's field: every one of them is held. */
const textFields = (root: ParentNode): Field[] =>
    [...root.querySelectorAll<Field>("input, textarea")].filter((field) => !["checkbox", "radio", "file", "hidden", "button", "submit", "reset", "range", "color"].includes(field.getAttribute("type") ?? "text"));

/** What a manager reads as a field's label: what it is labelled with, its title, the labels that hold it or point at it. */
const labelsOf = (field: Field): string[] => {
    const page = field.ownerDocument;
    const said = [field.getAttribute("aria-label"), field.getAttribute("title")];
    for (const id of (field.getAttribute("aria-labelledby") ?? "").split(/\s+/).filter(Boolean)) said.push(page.getElementById(id)?.textContent ?? null);
    for (const label of page.querySelectorAll("label")) if (label.contains(field) || (field.id && label.getAttribute("for") === field.id)) said.push(label.textContent);
    return said.filter((words): words is string => !!words?.trim());
};

const open = async (options: DummyOptions = {}) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy(options);
    mount(root, hooks);
    await settle();
    /** The two fields as they are drawn now: the account's, then the one somebody is added in. */
    const called = () => textFields(root)[0] as HTMLInputElement;
    const person = () => textFields(root)[1] as HTMLInputElement;
    const type = (field: HTMLInputElement, typed: string) => {
        field.value = typed;
        field.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const press = async (control: string | HTMLElement) => {
        (typeof control === "string" ? root.querySelector<HTMLElement>(control)! : control).click();
        await settle();
    };
    const add = async (who: string) => {
        type(person(), who);
        await press("#add");
    };
    /** Enter in the account's field: the form's press, with the person still in the field. */
    const enter = async () => {
        root.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
    };
    /** A button of the lists, by what it says. */
    const button = (within: string, says: string) => [...root.querySelectorAll<HTMLButtonElement>(`${within} button`)].find((one) => one.textContent === says)!;
    return { root, hooks, called, person, type, press, add, enter, button };
};

/**
 * EVERY SCREEN OF THE PAGE THAT HAS A FIELD, one after the other, each handed to `held` with its fields as they are
 * then drawn: the form as it opens (with an invitation and the person's accounts around it), typed in, with
 * somebody added, refused (a taken name), after "＋ New shared account", and as another account.
 */
const everyScreen = async (held: (field: Field, which: "called" | "person", screen: string) => void) => {
    const page = await open({ accounts: ["alice", "bob", "carol", "teamspace"], groups: [TREASURY, BOOKCLUB] });
    const look = (screen: string) => {
        const fields = textFields(page.root);
        // (A screen with no field in it would hold nothing: each of these has the two.)
        expect(fields, screen).toHaveLength(2);
        held(fields[0], "called", screen);
        held(fields[1], "person", screen);
    };
    look("as it opens");
    page.type(page.called(), "Our Team 1");
    page.type(page.person(), "@Bo");
    look("typed in");
    await page.add("bob");
    look("with somebody added");
    page.type(page.called(), "teamspace");
    await page.press("#create");
    expect(page.root.querySelector("#problem"), "the refusal is drawn").not.toBeNull();
    look("refused");
    page.type(page.called(), "ourteam12");
    await page.press("#create");
    expect(textFields(page.root), "the account that was made has no field").toHaveLength(0);
    await page.press("#another");
    look("after another is asked for");
    page.hooks.become("carol");
    await settle();
    look("as another account");
};

beforeEach(() => document.body.replaceChildren());

describe("the fields an account's name is typed in, on every screen they are drawn on", () => {
    it("say what the library has a field that is nobody's sign-in say: no completion, no correction, the managers' opt-outs", async () => {
        await everyScreen((field, which, screen) => {
            for (const [name, value] of Object.entries(QUIET_ATTRIBUTES)) expect(field.getAttribute(name), `${name} of ${which}, ${screen}`).toBe(value);
            expect(field.getAttribute("type"), `${which}, ${screen}`).toBe("text");
        });
    });

    it("have no `name`", async () => {
        await everyScreen((field, which, screen) => expect(field.hasAttribute("name"), `${which}, ${screen}`).toBe(false));
    });

    it("have an id with none of the words a manager reads, and the one label of each points at that id", async () => {
        await everyScreen((field, which, screen) => {
            expect(field.id, `${which}, ${screen}`).not.toBe("");
            expect(field.id, `${which}, ${screen}`).not.toMatch(WORDS_A_MANAGER_READS);
            const holding = [...field.ownerDocument.querySelectorAll("label")].filter((label) => label.contains(field));
            expect(
                holding.map((label) => label.getAttribute("for")),
                `${which}, ${screen}`,
            ).toEqual([field.id]);
            expect(field.ownerDocument.querySelectorAll(`label[for="${field.id}"]`), `${which}, ${screen}`).toHaveLength(1);
        });
    });

    it("have an example for a placeholder, with none of the words: a name the rule takes as it stands, somebody as they are typed", async () => {
        await everyScreen((field, which, screen) => {
            const example = field.getAttribute("placeholder") ?? "";
            expect(example, `${which}, ${screen}`).not.toMatch(WORDS_A_MANAGER_READS);
            if (which === "called") expect(fits(SAMPLE_RULE, example), `"${example}", ${screen}`).toBe(true);
            else {
                expect(example, screen).not.toBe("");
                expect(cleanPerson(SAMPLE_RULE, example), `"${example}", ${screen}`).toBe(example);
            }
        });
    });

    it("are said to a screen reader, and by every label, in words that are none of a manager's", async () => {
        await everyScreen((field, which, screen) => {
            expect((field.getAttribute("aria-label") ?? "").trim(), `${which}, ${screen}`).not.toBe("");
            for (const words of labelsOf(field)) expect(words, `${which}, ${screen}`).not.toMatch(WORDS_A_MANAGER_READS);
        });
    });

    it("the account's is described by what a name still needs, which is drawn, under an id with none of the words", async () => {
        await everyScreen((field, which, screen) => {
            const by = field.getAttribute("aria-describedby");
            if (which === "person") return expect(by, screen).toBeNull();
            expect(by ?? "", screen).not.toBe("");
            expect(by, screen).not.toMatch(WORDS_A_MANAGER_READS);
            // (What it names is in the page, and is the list of what a name needs.)
            expect(field.ownerDocument.getElementById(by!)?.querySelector("[data-mark]") ?? null, screen).not.toBeNull();
        });
    });
});

describe("the field the person is in is left as the view changes", () => {
    /** `field` with the person in it, and how often it was left since. */
    const inField = (field: HTMLInputElement) => {
        field.focus();
        expect(document.activeElement).toBe(field);
        const count = { left: 0 };
        field.addEventListener("blur", () => count.left++);
        return count;
    };

    it("at the press that sends it, while the form is still up", async () => {
        const page = await open({ hold: true });
        page.type(page.called(), "ourteam12");
        const count = inField(page.called());
        await page.enter();
        expect(page.hooks.calls).toEqual(["create ourteam12 [alice] 1"]);
        expect(page.root.querySelector("#create")!.textContent).toBe("Creating…");
        expect(count.left).toBe(1);
    });

    it("as another screen is drawn in place of the form", async () => {
        const page = await open();
        page.type(page.person(), "bo");
        const count = inField(page.person());
        page.hooks.become("");
        await settle();
        expect(page.root.querySelector("#sign-in")).not.toBeNull();
        expect(count.left).toBe(1);
    });

    it("as the dock is asked to go on as one of the person's shared accounts", async () => {
        const page = await open({ groups: [TREASURY] });
        page.type(page.called(), "ourteam");
        const count = inField(page.called());
        await page.press(page.button('[data-group="treasury"]', "Switch"));
        expect(page.hooks.calls).toEqual(["switch treasury"]);
        expect(count.left).toBe(1);
    });

    it("as the page of what waits is asked for", async () => {
        const page = await open({ groups: [TREASURY] });
        page.type(page.called(), "ourteam");
        const count = inField(page.called());
        await page.press(page.button('[data-waiting="7"]', "Review"));
        expect(page.hooks.calls).toEqual(["review treasury 7"]);
        expect(count.left).toBe(1);
    });

    it("as an invitation is answered", async () => {
        const page = await open({ groups: [BOOKCLUB], hold: true });
        page.type(page.called(), "ourteam");
        const count = inField(page.called());
        await page.press(page.button('[data-invite="bookclub"]', "Accept"));
        expect(page.hooks.calls).toEqual(["accept bookclub"]);
        expect(count.left).toBe(1);
    });

    it("and is NOT left while the same screen is drawn again: adding somebody and choosing the number take nobody out of their field", async () => {
        const page = await open();
        page.type(page.person(), "bob");
        const adding = inField(page.person());
        page.person().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
        await settle();
        expect([...page.root.querySelectorAll<HTMLElement>("[data-person]")].map((row) => row.dataset.person)).toEqual(["alice", "bob"]);
        expect(adding.left).toBe(0);
        expect(document.activeElement).toBe(page.person());

        page.type(page.called(), "ourteam");
        const naming = inField(page.called());
        await page.press("#fewer");
        expect(page.root.querySelector("#needed-count")!.textContent).toBe("1 of 2");
        expect(naming.left).toBe(0);
        expect(document.activeElement).toBe(page.called());
        expect(page.called().value).toBe("ourteam");
    });
});
