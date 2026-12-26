// THE ACCOUNT PAGE'S FIELD THAT TAKES WHO TO ADD (the People tab), drawn in happy-dom: the account page's own module
// (packages/system/AuthSig/ui/site/main.js, which draws the shared account's page too) as it is, over
// ../../site/hooks.js as it is. The field takes an account's name and is NOBODY'S SIGN-IN.
//
// THE FAULT THIS HOLDS OFF (the owner, 21 Dec 2026, on "New account": a browser's list of saved passwords drawn over
// the form). A password manager decides by guessing: a text field whose id, `name`, placeholder or label says
// "name", "user" or "account" is taken for a sign-in's first field. This one said "Add person: account name" in its
// placeholder and to a screen reader.
//
// Held here, ON THE ELEMENTS THE PAGE DRAWS: every text field of the tab says what the library has such a field say
// (common-lib quiet-field.ts), has no `name`, has none of a manager's words in its id, its placeholder or what
// labels it, and has an example for a placeholder that the page itself takes as a person to add; and the field is
// left as what is drawn goes (the list a browser drew over a field goes with the field's focus).
//
// What a real password manager draws is not something happy-dom has: the walk asks an engine for the same
// (../../e2e/public-walk.mjs), and no engine here is Safari.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";
import { world } from "./world";

const { hooks } = (await import("../../site/hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

const ME = "erin";
const ACCOUNT = "larimer1";
const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
/** Every text field the page shows now. */
const fields = () => [...page().querySelectorAll<HTMLInputElement | HTMLTextAreaElement>("input, textarea")].filter((field) => !["checkbox", "radio", "file", "hidden"].includes(field.getAttribute("type") ?? "text"));
const field = () => fields()[0] as HTMLInputElement;
/** What labels a field: the labels that point at it or hold it. */
const labelsOf = (one: HTMLInputElement | HTMLTextAreaElement) => [...page().querySelectorAll<HTMLLabelElement>("label")].filter((label) => label.contains(one) || (one.id && label.htmlFor === one.id)).map((label) => label.textContent ?? "");

/** The account's record as the client plugin gives it: the person may change who is in it. */
const RECORD = {
    account: ACCOUNT,
    status: "ok",
    members: [
        { account: "alice", checker: "", checker_account: "", key: "", level: "approve", label: "" },
        { account: ME, checker: "", checker_account: "", key: "", level: "approve", label: "" },
        { account: "carol", checker: "", checker_account: "", key: "", level: "view", label: "" },
    ],
    members_hidden: false,
    invited: [],
    defined_by: "",
    approvals_needed: "2",
    approvers: "2",
    public: false,
    control_needed: "2",
    lifetime: "604800",
    changes: "1",
    changed: "2026-12-14T02:15:00",
    your_level: "approve",
};
const serve = () => {
    world.preLoadPlugins = async () => {};
    world.read = async (method, args) => {
        if (method === "names") return args.accounts as string[];
        if (method === "record") return args.account === ACCOUNT ? structuredClone(RECORD) : null;
        if (method === "waiting_count") return 0;
        if (method === "may_act") return "approve";
        if (method === "proposal") return null;
        return [];
    };
    world.functionCall = async () => undefined;
};
/** Shows the People tab of the account, as the person, over the real hooks module. */
const show = async (tab = "people") => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    location.hash = `#/${ACCOUNT}/${tab}`;
    world.change(ME);
    await settle();
};
/** How often the field `one` was left (a browser takes its own list away with the focus). */
const leavings = (one: HTMLElement) => {
    const seen = { count: 0 };
    one.addEventListener("blur", () => seen.count++);
    return seen;
};

beforeAll(async () => {
    // (The page asks nothing by the clock in a test.)
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    world.hooks = hooks;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(async () => {
    serve();
    await show();
});

describe("the field that takes who to add, on the People tab of somebody who may change the account", () => {
    it("is the tab's one text field, and says what the library has a field that is nobody's sign-in say", () => {
        expect(fields()).toHaveLength(1);
        for (const one of fields()) expect(Object.fromEntries(Object.keys(QUIET_ATTRIBUTES).map((name) => [name, one.getAttribute(name)]))).toEqual(QUIET_ATTRIBUTES);
    });
    it("has no `name`, and is a plain text field", () => {
        for (const one of fields()) expect([one.hasAttribute("name"), one.getAttribute("type")]).toEqual([false, "text"]);
    });
    it("says none of the words a password manager reads: not in its id, its placeholder, what a screen reader is told, a title or a label", () => {
        for (const one of fields())
            for (const said of [one.id, one.getAttribute("placeholder") ?? "", one.getAttribute("aria-label") ?? "", one.getAttribute("title") ?? "", ...labelsOf(one)]) expect(said).not.toMatch(WORDS_A_MANAGER_READS);
    });
    it("tells a screen reader what it is for, in words of its own", () => {
        expect((field().getAttribute("aria-label") ?? "").trim()).not.toBe("");
    });
    it("has an example for a placeholder: typed as it stands and added, the page takes it as a person", async () => {
        const example = field().getAttribute("placeholder") ?? "";
        expect(example).not.toBe("");
        expect(page().querySelector(`.prow[data-member="${example}"]`)).toBeNull();
        field().value = example;
        page().querySelector<HTMLButtonElement>('[data-do="add"]')!.click();
        await settle();
        expect(page().querySelector("#said")).toBeNull();
        expect([...page().querySelectorAll<HTMLElement>(`.prow[data-member="${example}"] .nm small`)].map((small) => small.textContent)).toEqual(["Not saved yet"]);
    });
});

describe("the field is left as what is drawn goes", () => {
    it("is not left while the person types in it", () => {
        const one = field();
        one.focus();
        const left = leavings(one);
        for (const typed of ["b", "bo", "bob"]) {
            one.value = typed;
            one.dispatchEvent(new Event("input", { bubbles: true }));
        }
        expect([document.activeElement === one, left.count]).toEqual([true, 0]);
    });
    it("is left when a person is added and the tab is drawn again (a press on a button does not take a field's focus in Safari)", async () => {
        const one = field();
        one.focus();
        const left = leavings(one);
        one.value = "dave";
        page().querySelector<HTMLButtonElement>('[data-do="add"]')!.click();
        await settle();
        expect(page().querySelector('.prow[data-member="dave"]')).not.toBeNull();
        expect([one.isConnected, left.count]).toEqual([false, 1]);
    });
    it("is left when the person goes to another tab", async () => {
        const one = field();
        one.focus();
        const left = leavings(one);
        location.hash = `#/${ACCOUNT}/waiting`;
        window.dispatchEvent(new Event("hashchange"));
        await settle();
        expect(page().querySelector<HTMLElement>("#tab")?.dataset.tab).toBe("waiting");
        expect([one.isConnected, left.count >= 1]).toEqual([false, true]);
    });
    it("is left when nobody is signed in any more and the page says so in its place", async () => {
        const one = field();
        one.focus();
        const left = leavings(one);
        world.change(null);
        await settle();
        expect(page().querySelector('[data-card="nobody"]')).not.toBeNull();
        expect([one.isConnected, left.count]).toEqual([false, 1]);
    });
});
