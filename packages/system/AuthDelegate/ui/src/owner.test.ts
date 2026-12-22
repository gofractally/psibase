// The page of the account in use (index.html) with the dummy hooks, drawn in happy-dom.
import { beforeEach, describe, expect, it } from "vitest";

import { type DummyOptions, makeDummy } from "./hooks-dummy";
import { mountOwner } from "./owner";

const open = (options: DummyOptions = {}) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy(options);
    const mounted = mountOwner(root, hooks);
    return { root, hooks, mounted, q: (selector: string) => root.querySelector<HTMLElement>(selector) };
};
/** What the page says outside Details. */
const said = (root: HTMLElement) => {
    const copy = root.cloneNode(true) as HTMLElement;
    copy.querySelectorAll("details").forEach((details) => details.remove());
    return copy.textContent ?? "";
};

beforeEach(() => document.body.replaceChildren());

describe("the page of the account in use", () => {
    it("shows the account and who owns it, and offers nothing to press", () => {
        const page = open({ user: "alice", owned: ["corner-shop"] });
        page.hooks.become("corner-shop");
        expect(page.q("#account")!.dataset.account).toBe("corner-shop");
        expect(page.q("h1")!.textContent).toBe("@corner-shop");
        expect(page.q("#owner")!.textContent).toBe("Owned byA@alice");
        expect(page.root.querySelectorAll("button, input").length).toBe(0);
        // (It is not the page that makes an account.)
        expect(page.q("#handle")).toBeNull();
        expect(page.q("#create")).toBeNull();
    });

    it("shows the account alone where it has no owner, and where the hooks cannot say", () => {
        const none = open({ user: "alice" });
        expect(none.q("h1")!.textContent).toBe("@alice");
        expect(none.q("#owner")).toBeNull();
        expect(none.q("#details")).toBeNull();
        const silent = open({ user: "alice", owned: ["corner-shop"], saysOwner: false });
        silent.hooks.become("corner-shop");
        expect(silent.q("h1")!.textContent).toBe("@corner-shop");
        expect(silent.q("#owner")).toBeNull();
        expect(silent.hooks.watching()).toBe(0);
    });

    it("follows the session: another account's owner is never shown as this one's", () => {
        const page = open({ user: "alice", owned: ["corner-shop"] });
        page.hooks.become("corner-shop");
        expect(page.q("#account")!.dataset.owner).toBe("alice");
        page.hooks.become("alice");
        expect(page.q("#account")!.dataset.account).toBe("alice");
        expect(page.q("#owner")).toBeNull();
    });

    it("has the sign-in press and nothing else where nobody is signed in", () => {
        const page = open({ user: "" });
        expect(page.q("#account")).toBeNull();
        page.q("#sign-in")!.click();
        expect(page.hooks.calls).toEqual(["sign-in"]);
        expect(page.root.querySelectorAll("button.primary").length).toBe(1);
    });

    it("says no word of what things are made of outside Details, and closes its watch when taken away", () => {
        const page = open({ user: "alice", owned: ["corner-shop"] });
        page.hooks.become("corner-shop");
        expect(said(page.root)).not.toMatch(/auth-delg|plugin|transaction|service|query/i);
        expect(page.hooks.watching()).toBe(1);
        page.mounted.stop();
        expect(page.hooks.watching()).toBe(0);
    });
});
