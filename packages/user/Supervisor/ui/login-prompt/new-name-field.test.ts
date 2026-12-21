// THE LOGIN PROMPT'S "CREATE AN ACCOUNT", drawn in happy-dom: the prompt's own component
// (packages/user/Host/LoginPrompt/ui/src/create-prompt.tsx) as it is, with the shared form it is made of as it is.
// What is played: the network's name, whether a name is taken, and the making of the account (the prompt's hooks).
// The test is here because the prompt's page has no test tools of its own (see vitest.config.mts).
//
// THE FAULT THIS HOLDS OFF (the owner, 21 Dec 2026, on "New account": a browser's list of saved passwords drawn over
// the form). The name a NEW account is to have is nobody's sign-in: the account is not there yet. A password manager
// decides by guessing: a text field whose id, `name`, placeholder or label says "name", "user" or "account" is
// taken for a sign-in's first field. This one had the label and the placeholder "Account name", and the `name`
// "account".
//
// Held here, ON THE ELEMENTS THE PROMPT DRAWS: its one text field says what the library has such a field say
// (common-lib quiet-field.ts), has no `name`, has none of a manager's words in its id, its placeholder, what a
// screen reader is told or any label of the form, has an example for a placeholder that the form itself takes as
// the name of an account to make; and the field is left as the key's step takes the form's place.
//
// What a real password manager draws is not something happy-dom has, and no engine here is Safari.
import { act, createElement } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { CreatePrompt } from "../../../Host/LoginPrompt/ui/src/create-prompt";

/** What the prompt's hooks were asked: the accounts it had made. */
const asked = vi.hoisted(() => ({ made: [] as string[] }));
vi.mock("@shared/hooks/use-branding", () => ({ useBranding: () => ({ data: "psibase" }) }));
vi.mock("@shared/lib/get-account", () => ({ getAccount: async () => null }));
vi.mock("@shared/lib/b64-key-utils", () => ({ pemToB64: (pem: string) => pem }));
vi.mock("../../../Host/LoginPrompt/ui/src/hooks/use-create-account", () => ({
    useCreateAccount: () => ({ mutateAsync: async (name: string) => (asked.made.push(name), "a key") }),
}));
vi.mock("../../../Host/LoginPrompt/ui/src/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutateAsync: async () => {} }) }));
// (The steps after the form, and the card around it, are not what is tested: each is a plain box.)
vi.mock("@shared/components/account-key/save-key-step", async () => {
    const { createElement } = await import("react");
    return { SaveKeyStep: ({ accountName }: { accountName: string }) => createElement("div", { id: "save-key", "data-for": accountName }) };
});
vi.mock("@shared/components/account-key/confirm-key-step", () => ({ ConfirmKeyStep: () => null }));
vi.mock("@shared/components/branded-glowing-card", async () => {
    const { createElement } = await import("react");
    return { BrandedGlowingCard: ({ children }: { children: unknown }) => createElement("div", { id: "card" }, children as never) };
});
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
const draw = async () => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(createElement(CreatePrompt)));
};
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    document.body.innerHTML = "";
    asked.made.length = 0;
});

/** Every text field the prompt shows now. */
const fields = () => [...document.querySelectorAll<HTMLInputElement>("input, textarea")].filter((field) => !["checkbox", "radio", "file", "hidden"].includes(field.getAttribute("type") ?? "text"));
const field = () => fields()[0];
/** What every label of the form says: one beside a field is read with it, whether or not it points at it. */
const labels = () => [...document.querySelectorAll<HTMLLabelElement>("form label")].map((label) => label.textContent ?? "");
/** Types `value` into a field React holds, as a person's keys do. */
const type = async (input: HTMLInputElement, value: string) =>
    act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
/** Waits, a little at a time and each time letting React draw, until `holds` does: at most 4 seconds. */
const until = async (holds: () => boolean) => {
    for (let waited = 0; waited < 4000 && !holds(); waited += 20) await act(async () => new Promise<void>((done) => setTimeout(done, 20)));
};
const button = () => document.querySelector<HTMLButtonElement>('form button[type="submit"]')!;
/** Presses the form's own button once the form lets it be pressed, and waits until the form is gone. */
const create = async () => {
    await until(() => !button().disabled);
    expect(button().disabled).toBe(false);
    await act(async () => button().click());
    await until(() => document.querySelector("form") === null);
};

describe("the field that takes the name a new account is to have", () => {
    it("is the form's one text field, and says what the library has a field that is nobody's sign-in say", async () => {
        await draw();
        expect(fields()).toHaveLength(1);
        expect(Object.fromEntries(Object.keys(QUIET_ATTRIBUTES).map((name) => [name, field().getAttribute(name)]))).toEqual(QUIET_ATTRIBUTES);
    });
    it("has no `name`, and is a plain text field", async () => {
        await draw();
        expect([field().hasAttribute("name"), field().getAttribute("type")]).toEqual([false, "text"]);
    });
    it("says none of the words a password manager reads: not in its id, its placeholder, what a screen reader is told or a title, and no label of the form says one", async () => {
        await draw();
        for (const said of [field().id, field().getAttribute("placeholder") ?? "", field().getAttribute("aria-label") ?? "", field().getAttribute("title") ?? "", ...labels()]) expect(said).not.toMatch(WORDS_A_MANAGER_READS);
    });
    it("tells a screen reader what it is for, in words of its own", async () => {
        await draw();
        expect((field().getAttribute("aria-label") ?? "").trim()).not.toBe("");
    });
    it("has an example for a placeholder: typed as it stands, the form makes the account of that name", async () => {
        await draw();
        const example = field().getAttribute("placeholder") ?? "";
        expect(example).not.toBe("");
        await type(field(), example);
        expect(field().value).toBe(example);
        await create();
        expect(asked.made).toEqual([example]);
        expect(document.querySelector<HTMLElement>("#save-key")?.dataset.for).toBe(example);
    });
});

describe("the field is left as the form goes", () => {
    it("is not left while the person types in it", async () => {
        await draw();
        const one = field();
        one.focus();
        let left = 0;
        one.addEventListener("blur", () => left++);
        for (const typed of ["a", "al", "alice", "alice1"]) await type(one, typed);
        expect([document.activeElement === one, field() === one, left]).toEqual([true, true, 0]);
    });
    it("is left when the account is made and the key's step takes the form's place", async () => {
        await draw();
        const one = field();
        one.focus();
        let left = 0;
        one.addEventListener("blur", () => left++);
        await type(one, "alice123");
        await create();
        expect([document.querySelector("#save-key") !== null, one.isConnected, left]).toEqual([true, false, 1]);
    });
});
