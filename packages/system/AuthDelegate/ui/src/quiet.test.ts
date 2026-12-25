// "New account", drawn with the dummy hooks in happy-dom: WHAT ITS TEXT FIELD SAYS TO A BROWSER.
//
// The field takes a new account's name and is nobody's sign-in. A password manager decides by guessing: a text
// field whose id, `name`, placeholder or label has a sign-in's word is taken for a sign-in's first field, and the
// manager lays its list of saved sign-ins over it (Safari's iCloud Passwords did, over this very field).
//
// Everything here is held ON THE DRAWN ELEMENTS, on every screen of the page that has a field, with the library's
// own words and attributes (common-lib `quiet-field.ts`). The list itself is a browser's: no test here claims it.
import { beforeEach, describe, expect, it } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";
import { type DummyOptions, SAMPLE_RULE, makeDummy } from "./hooks-dummy";
import { fits, mount } from "./page";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};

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
    const field = () => textFields(root)[0] as HTMLInputElement;
    const type = (typed: string) => {
        field().value = typed;
        field().dispatchEvent(new Event("input", { bubbles: true }));
    };
    const press = async (selector: string) => {
        root.querySelector<HTMLElement>(selector)!.click();
        await settle();
    };
    /** Enter in the field: the form's press, with the person still in the field. */
    const enter = async () => {
        root.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
    };
    return { root, hooks, field, type, press, enter };
};

/**
 * EVERY SCREEN OF THE PAGE THAT HAS A FIELD, one after the other, each handed to `held` with its fields as they are
 * then drawn: the form as it opens, typed in, drawn again for another rule, refused (a taken name), after
 * "＋ New account", and as another account.
 */
const everyScreen = async (held: (field: Field, screen: string) => void) => {
    const page = await open({ taken: ["bobsmith1"] });
    const seen: string[] = [];
    const look = (screen: string) => {
        const fields = textFields(page.root);
        // (A screen with no field in it would hold nothing: each of these has the one.)
        expect(fields, screen).toHaveLength(1);
        for (const field of fields) held(field, screen);
        seen.push(screen);
    };
    look("as it opens");
    page.type("Shop Front");
    look("typed in");
    page.hooks.setRule({ ...SAMPLE_RULE, min: 3 });
    look("drawn again for another rule");
    page.type("bobsmith1");
    await page.press("#create");
    expect(page.root.querySelector("#problem"), "the refusal is drawn").not.toBeNull();
    look("refused");
    page.type("shopfront");
    await page.press("#create");
    expect(textFields(page.root), "the account that was made has no field").toHaveLength(0);
    await page.press("#another");
    look("after another is asked for");
    page.hooks.become("carol");
    await settle();
    look("as another account");
    return seen;
};

beforeEach(() => document.body.replaceChildren());

describe("the field a new account's name is typed in, on every screen it is drawn on", () => {
    it("says what the library has a field that is nobody's sign-in say: no completion, no correction, the managers' opt-outs", async () => {
        await everyScreen((field, screen) => {
            for (const [name, value] of Object.entries(QUIET_ATTRIBUTES)) expect(field.getAttribute(name), `${name}, ${screen}`).toBe(value);
            expect(field.getAttribute("type"), screen).toBe("text");
        });
    });

    it("has no `name`", async () => {
        await everyScreen((field, screen) => expect(field.hasAttribute("name"), screen).toBe(false));
    });

    it("has an id with none of the words a manager reads, and its label points at that id", async () => {
        await everyScreen((field, screen) => {
            expect(field.id, screen).not.toBe("");
            expect(field.id, screen).not.toMatch(WORDS_A_MANAGER_READS);
            const pointing = [...field.ownerDocument.querySelectorAll("label[for]")].map((label) => label.getAttribute("for"));
            expect(pointing, screen).toEqual([field.id]);
        });
    });

    it("has an example of a name for a placeholder: none of the words, and typed as it stands it is a name the rule takes", async () => {
        await everyScreen((field, screen) => {
            const example = field.getAttribute("placeholder") ?? "";
            expect(example, screen).not.toMatch(WORDS_A_MANAGER_READS);
            expect(fits(SAMPLE_RULE, example), `"${example}", ${screen}`).toBe(true);
        });
    });

    it("is said to a screen reader, and by every label, in words that are none of a manager's", async () => {
        await everyScreen((field, screen) => {
            expect((field.getAttribute("aria-label") ?? "").trim(), screen).not.toBe("");
            for (const words of labelsOf(field)) expect(words, screen).not.toMatch(WORDS_A_MANAGER_READS);
        });
    });

    it("is described by what a name still needs, which is drawn, under an id with none of the words", async () => {
        await everyScreen((field, screen) => {
            const by = field.getAttribute("aria-describedby") ?? "";
            expect(by, screen).not.toBe("");
            expect(by, screen).not.toMatch(WORDS_A_MANAGER_READS);
            // (What it names is in the page, and is the list of what a name needs.)
            expect(field.ownerDocument.getElementById(by)?.querySelector("[data-mark]") ?? null, screen).not.toBeNull();
        });
    });
});

describe("the field is left as the view changes", () => {
    /** The field with the person in it, and how often it was left since. */
    const inField = (page: Awaited<ReturnType<typeof open>>) => {
        const field = page.field();
        field.focus();
        expect(document.activeElement).toBe(field);
        const count = { left: 0 };
        field.addEventListener("blur", () => count.left++);
        return count;
    };

    it("at the press that sends it, while the form is still up", async () => {
        const page = await open({ hold: true });
        page.type("shopfront");
        const count = inField(page);
        await page.enter();
        expect(page.hooks.calls).toEqual(["create shopfront"]);
        expect(page.root.querySelector("#create")!.textContent).toBe("Creating…");
        expect(count.left).toBe(1);
    });

    it("as another screen is drawn in place of the form", async () => {
        const page = await open();
        page.type("shopfront");
        const count = inField(page);
        page.hooks.become("");
        await settle();
        expect(page.root.querySelector("#sign-in")).not.toBeNull();
        expect(count.left).toBe(1);
    });

    it("as the dock is asked to go on as another account from the list under the form", async () => {
        const page = await open({ owned: ["corner-shop"] });
        page.type("shop");
        const count = inField(page);
        await page.press('[data-owned="corner-shop"] button');
        expect(page.hooks.calls).toEqual(["switch corner-shop"]);
        expect(count.left).toBe(1);
    });

    it("and is NOT left while the same screen is drawn again: an answer that arrives takes nobody out of the field", async () => {
        const page = await open();
        page.type("shop");
        const count = inField(page);
        page.hooks.setRule({ ...SAMPLE_RULE, min: 3 });
        await settle();
        expect(count.left).toBe(0);
        expect(document.activeElement).toBe(page.field());
        expect(page.field().value).toBe("shop");
    });
});
