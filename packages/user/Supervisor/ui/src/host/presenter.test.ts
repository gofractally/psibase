// @vitest-environment node
// The headless presenter (./presenter.ts) against the cases every presenter
// passes (./presenter-cases.ts), and what is its own: it draws nothing, and
// while the dock on `home` exists it tells that dock what to draw.
import fs from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { dockPresenter, headlessPresenter, isDocked, presenterFor } from "./presenter";
import { presenterCases } from "./presenter-cases";

presenterCases("headless", () => ({
    presenter: headlessPresenter,
    // (It shows for no channel.)
    plain: (app, send) => ({ app, send }),
}));

presenterCases("the dock's", () => ({
    presenter: dockPresenter,
    // A channel the dock's entry page made for an app's frame.
    shows: (app, send) => ({ app, docked: true, send }),
    // (The terminal page's channel there: nothing is shown for it.)
    plain: (app, send) => ({ app, shell: "cli", docked: true, send }),
}));

describe("the headless presenter", () => {
    it("draws nothing and asks nobody: no approval shown for any channel, no first-write question, no telling, no word on the account", async () => {
        for (const channel of [{ app: "shop" }, { app: "tokens", shell: "cli" }, { app: "shop", docked: true }]) {
            const sent: unknown[] = [];
            const on = { ...channel, send: (payload: unknown) => void sent.push(payload) };
            expect(headlessPresenter.showsFor(on)).toBe(false);
            expect(headlessPresenter.showApproval(on, "tokens", "abc", 7)).toBe(false);
            headlessPresenter.endApproval(on, "tokens", "abc", 7);
            expect(sent).toEqual([]);
        }
        const page = { app: "shop", send: () => undefined };
        expect(await headlessPresenter.askFirstWrite(page, "shop", "alice")).toBe("not-asked");
        expect(headlessPresenter.transaction(page, { app: "shop", id: "ab", block: 3 })).toBeUndefined();
        expect(headlessPresenter.account("shop", "alice")).toBeUndefined();
    });
});

describe("the dock's presenter, and which channel has which", () => {
    it("for a channel of an app's frame in the dock: the dock's page is told whose page to put on top and when to take it down, on the asking page's own channel", () => {
        const sent: unknown[] = [];
        const on = { app: "shop", docked: true, send: (payload: unknown) => void sent.push(payload) };
        expect(isDocked(on)).toBe(true);
        expect(dockPresenter.showApproval(on, "tokens", "abc", 7)).toBe(true);
        dockPresenter.endApproval(on, "tokens", "abc", 7);
        expect(sent).toEqual([
            { kind: "dock-present", session: 7, app: "tokens", request: "abc" },
            { kind: "dock-dismiss", session: 7, app: "tokens", request: "abc" },
        ]);
    });
    it("nothing is shown for the terminal page's channels there, nor for a channel the dock's entry did not make", () => {
        for (const channel of [{ app: "tokens", shell: "cli", docked: true }, { app: "shop" }, { app: "shop", docked: "yes" as unknown as boolean }]) {
            const sent: unknown[] = [];
            const on = { ...channel, send: (payload: unknown) => void sent.push(payload) };
            expect(dockPresenter.showsFor(on)).toBe(false);
            expect(dockPresenter.showApproval(on, "tokens", "abc", 7)).toBe(false);
            dockPresenter.endApproval(on, "tokens", "abc", 7);
            expect(sent).toEqual([]);
        }
    });
    it("a channel has the dock's presenter only if the dock's entry page made it: one host serves the user's every tab", () => {
        expect(presenterFor({ docked: true })).toBe(dockPresenter);
        expect(presenterFor({})).toBe(headlessPresenter);
        expect(presenterFor({ shell: "home" })).toBe(headlessPresenter);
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
