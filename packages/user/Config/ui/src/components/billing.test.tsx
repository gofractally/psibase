// @vitest-environment happy-dom
//
// Billing's "fees paid to" field, drawn over its hooks mocked at their API: what the field says to a browser, and
// that an account nobody has is still refused before anything is asked of the chain.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { Billing } from "./billing";

const asked: unknown[] = [];
/** Each account the field's check looked for. */
const looked: string[] = [];
vi.mock("@/hooks/use-billing-token", () => ({ useBillingToken: () => ({ data: undefined, isLoading: false }) }));
vi.mock("@/hooks/use-set-enable-billing", () => ({ useSetEnableBilling: () => ({ mutateAsync: async () => undefined, error: null, isError: false, reset: () => undefined }) }));
vi.mock("@/hooks/use-set-fee-receiver-account", () => ({
    useSetFeeReceiverAccount: () => ({ mutateAsync: async (args: unknown) => void asked.push(args), error: null, isError: false, reset: () => undefined }),
}));
vi.mock("@shared/hooks/use-billing-config", () => ({ useBillingConfig: () => ({ data: { feeReceiver: null, enabled: false }, isLoading: false }) }));
// The chain as the field's check sees it: alice has an account, nobody else has.
vi.mock("@shared/lib/get-account", () => ({ getAccount: async (who: string) => (looked.push(who), who === "alice" ? { accountNum: "alice", authService: "auth-sig" } : undefined) }));
vi.mock("@shared/components/avatar", () => ({ Avatar: () => null }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let root: Root | null = null;
const show = async () => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<Billing />));
};
const words = (el: Element | null) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const type = async (input: HTMLInputElement, text: string) => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
/** Waits, by polling, for `shown` to hold (a few seconds at most): the field's checks answer in their own time. */
const until = async (shown: () => boolean) => {
    for (const end = Date.now() + 4000; !shown() && Date.now() < end; ) await act(async () => void (await new Promise((done) => setTimeout(done, 20))));
};
/** The "fees paid to" field: the one text field of the form that is not the token's id. */
const paidTo = () => Array.from(document.querySelectorAll<HTMLInputElement>("form input")).find((input) => input.id !== "billing-token-id")!;
/** The token and the account typed, Save pressed, and the wait for `shown`. */
const save = async (who: string, shown: () => boolean) => {
    await type(document.querySelector<HTMLInputElement>("#billing-token-id")!, "1");
    await type(paidTo(), who);
    // (The form takes no Save while the check of what was typed is still to answer: it answers a moment after the last key.)
    await until(() => looked.includes(who));
    const button = document.querySelector<HTMLButtonElement>('form button[type="submit"]')!;
    await act(async () => button.click());
    await until(shown);
};
const says = (text: string) => () => words(document.body).includes(text);

beforeEach(() => {
    document.body.innerHTML = "";
    asked.length = 0;
    looked.length = 0;
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("Billing: who the fees are paid to", () => {
    // THE FAULT: the field was the shared sign-in field, which gives its input a `name` with "account" in it: a
    // password manager takes it for a sign-in's and lays its saved accounts over it.
    it("is nobody's sign-in to a browser: no name, an example for a placeholder, the library's attributes", async () => {
        await show();
        const input = paidTo();
        expect(input.hasAttribute("name")).toBe(false);
        expect(input.getAttribute("placeholder")).toBe("alice");
        expect([input.getAttribute("type"), input.getAttribute("autocomplete"), input.getAttribute("data-form-type"), input.getAttribute("data-1p-ignore")]).toEqual(["text", "off", "other", "true"]);
        for (const said of [input.id, input.getAttribute("aria-label") ?? ""]) expect(said).not.toMatch(WORDS_A_MANAGER_READS);
        expect(words(document.body)).toContain("Billing fees paid to:");
    });
    // THE FAULT: the field made quiet without the check it had: an account nobody has is sent to the chain.
    it("still refuses an account nobody has, in the same words, and asks nothing of the chain", async () => {
        await show();
        await save("nobody", says("Account does not exist"));
        expect(words(document.body)).toContain("Account does not exist");
        expect(asked).toEqual([]);
    });
    it("still refuses what cannot be an account at all", async () => {
        await show();
        await save("Not An Account", says("Account must start"));
        expect(words(document.body)).toContain("Account must start with a letter or number");
        expect(asked).toEqual([]);
    });
    it("an account that exists is saved with the token", async () => {
        await show();
        await save("alice", () => asked.length > 0);
        expect(words(document.body)).not.toContain("Account does not exist");
        expect(asked).toEqual([["alice", 1]]);
    });
});
