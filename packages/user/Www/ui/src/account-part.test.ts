// @vitest-environment happy-dom
// The front page's one part that depends on who is signed in (account-part.ts). What index.html has for it: page.test.ts.
import { beforeEach, describe, expect, it } from "vitest";

import { homeAddress, showAccount } from "./account-part";

const AT = { protocol: "https:", host: "www.net.example:8443" };
const PARTS = `
    <a data-when="out" data-sign-in href="/">Log in</a>
    <span data-when="in" data-avatar role="img"></span>
    <a data-when="in" data-open-home href="/">Open Home</a>`;

describe("who the front page is shown to", () => {
    beforeEach(() => {
        document.body.innerHTML = PARTS;
        delete document.documentElement.dataset.account;
    });
    const mark = () => document.querySelector<HTMLElement>("[data-avatar]")!;

    it("SIGNED IN: the root says so, the mark is the account's initial and is named, and Open Home leads to Home on this network", () => {
        showAccount(document, AT, "bob7");
        expect(document.documentElement.dataset.account).toBe("in");
        expect(mark().textContent).toBe("b");
        expect(mark().getAttribute("aria-label")).toBe("Signed in as bob7");
        expect(document.querySelector<HTMLAnchorElement>("[data-open-home]")!.href).toBe("https://home.net.example:8443/");
    });
    it("NOBODY, and a node that could not be asked: a visitor's page, and no mark of anyone", () => {
        for (const answer of [null, undefined, ""] as const) {
            showAccount(document, AT, "bob7");
            showAccount(document, AT, answer);
            expect(document.documentElement.dataset.account).toBe("out");
            expect(mark().textContent).toBe("");
            expect(mark().hasAttribute("aria-label")).toBe(false);
        }
    });
    it("Home's address is on this page's own network, whatever its labels", () => {
        expect(homeAddress({ protocol: "https:", host: "www.a.b.lvh.me" })).toBe("https://home.a.b.lvh.me/");
    });
});
