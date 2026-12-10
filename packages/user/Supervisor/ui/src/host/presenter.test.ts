// @vitest-environment node
// The headless presenter (./presenter.ts) against the cases every presenter
// passes (./presenter-cases.ts), and what is its own: it draws nothing, and
// while the dock on `home` exists it tells that dock what to draw.
import fs from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { headlessPresenter, isDocked } from "./presenter";
import { presenterCases } from "./presenter-cases";

presenterCases("headless", () => ({
    presenter: headlessPresenter,
    // (The one channel it "shows" for: an app's page carried by the dock on `home`, which does the drawing.)
    shows: (app, send) => ({ app, shell: "home", send }),
    plain: (app, send) => ({ app, send }),
}));

describe("the headless presenter", () => {
    it("draws nothing and asks nobody: no first-write question, no telling, no word on the account", async () => {
        const page = { app: "shop", send: () => undefined };
        expect(await headlessPresenter.askFirstWrite(page, "shop", "alice")).toBe("not-asked");
        expect(headlessPresenter.transaction(page, { app: "shop", id: "ab", block: 3 })).toBeUndefined();
        expect(headlessPresenter.account("shop", "alice")).toBeUndefined();
    });
    it("shows nothing for an app's page on its own host, nor for the terminal page (at its own address or in the dock)", () => {
        for (const channel of [{ app: "shop" }, { app: "tokens", shell: "cli" }, { app: "tokens", shell: "home", terminal: true }]) {
            const sent: unknown[] = [];
            const on = { ...channel, send: (payload: unknown) => void sent.push(payload) };
            expect(headlessPresenter.showsFor(on)).toBe(false);
            expect(headlessPresenter.showApproval(on, "tokens", "abc", 7)).toBe(false);
            headlessPresenter.endApproval(on, "tokens", "abc", 7);
            expect(sent).toEqual([]);
        }
    });
    it("for an app's page carried by the dock on `home`: that dock is told whose page to put on top and when to take it down, on the asking page's own channel", () => {
        const sent: unknown[] = [];
        const on = { app: "shop", shell: "home", send: (payload: unknown) => void sent.push(payload) };
        expect(isDocked(on)).toBe(true);
        expect(headlessPresenter.showApproval(on, "tokens", "abc", 7)).toBe(true);
        headlessPresenter.endApproval(on, "tokens", "abc", 7);
        expect(sent).toEqual([
            { kind: "dock-present", session: 7, app: "tokens", request: "abc" },
            { kind: "dock-dismiss", session: 7, app: "tokens", request: "abc" },
        ]);
    });
});

describe("THE CORE HAS NO LISTENER OF ITS OWN: which messages reach it is the entry page's to say", () => {
    const read = (file: string) => fs.readFileSync(path.join(__dirname, file), "utf8");
    it("the core's files attach nothing to the window's messages", () => {
        for (const file of ["frame.ts", "host.ts", "remote.ts", "presenter.ts", "consent.ts", "shell.ts"])
            expect(/\b(window|self|globalThis)\.addEventListener\(\s*"message"/.test(read(file)), file).toBe(false);
    });
    it("the headless way of hearing a page (its parent window, the app read from the origin) is a module only the headless entry imports", () => {
        expect(read("../host-entry.ts")).toContain('from "./host/headless-listener"');
        const others = fs.readdirSync(__dirname).filter((f) => f.endsWith(".ts") && !f.endsWith(".test.ts") && f !== "headless-listener.ts");
        for (const file of others) expect(read(file).includes("headless-listener\""), file).toBe(false);
    });
});
