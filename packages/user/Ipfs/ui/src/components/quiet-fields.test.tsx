// @vitest-environment happy-dom
//
// THE FILES APP'S FIELDS THAT TAKE AN ACCOUNT'S NAME AND ARE NOBODY'S SIGN-IN, as the page draws them: what each
// says to a browser and to a password manager.
import { readFileSync } from "node:fs";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { Landing } from "./landing";

vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    document.body.innerHTML = "";
});
const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

/** What a field must and must not say (the library's rule, read off the element). */
export const quiet = (input: HTMLInputElement) => {
    expect(input.hasAttribute("name")).toBe(false);
    for (const what of ["placeholder", "id", "aria-label"]) expect(input.getAttribute(what) ?? "", what).not.toMatch(WORDS_A_MANAGER_READS);
    expect(input.getAttribute("autocomplete")).toBe("off");
    expect(input.getAttribute("autocapitalize")).toBe("none");
    expect(input.getAttribute("spellcheck")).toBe("false");
    expect(input.getAttribute("data-1p-ignore")).toBe("true");
    expect(input.getAttribute("data-form-type")).toBe("other");
};

describe("the first page's “look at an account's files”", () => {
    // THE FAULT: Safari laid its list of saved accounts over the field: its placeholder said "account name".
    it("has an example as its placeholder, no name, and the managers' opt-outs; its label still points at it", async () => {
        const host = document.createElement("div");
        document.body.append(host);
        root = createRoot(host);
        await act(async () => root!.render(<Landing onSignIn={() => {}} onOpen={() => {}} />));
        const input = document.querySelector<HTMLInputElement>("#look-at")!;
        expect(input).toBeTruthy();
        quiet(input);
        expect(input.placeholder).toBe("alice");
        expect(document.querySelector('label[for="look-at"]')?.textContent).toBe("Or look at an account's files:");
    });
    it("is left before the account's files take the page's place", () => {
        expect(read("./landing.tsx")).toMatch(/leaveField\(\);\s*onOpen\?\.\(/);
    });
});

describe("the share sheet's list of who may read", () => {
    // THE FAULT: its words for a screen reader began "Accounts", and it did not turn the browser's own filling off.
    it("is made with the library's words, given last, and is left as the sheet is saved or put away", () => {
        const view = read("./host-view.tsx");
        const at = view.indexOf('data-testid="share-readers"');
        const input = view.slice(view.lastIndexOf("<input", at), view.indexOf("/>", at));
        expect(input.trimEnd().endsWith("{...quietProps(READERS_WORDS)}")).toBe(true);
        expect(input.replace(/data-testid="[^"]*"/, "")).not.toMatch(/placeholder=|\bname=|\bid=|aria-label=|autoComplete=/);
        expect(view).not.toMatch(/Accounts that may read/);
        expect(view).toMatch(/const share = [^\n]*\n\s*leaveField\(\);/);
        expect(view).toMatch(/onCancel=\{\(\) => \{\s*leaveField\(\);\s*setSharing\(null\);\s*\}\}/);
    });
});
