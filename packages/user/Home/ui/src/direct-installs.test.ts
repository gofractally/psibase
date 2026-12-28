import { afterEach, describe, expect, it, vi } from "vitest";
import type { AddDoings, May } from "./add-field";
import { directApps } from "./direct-apps";
import { directAccount, directAt, directLink } from "./direct-installs";
import { settingsAt, shownFor } from "./settings-core";

const origin = "https://home.demo.test:9060";
const app = "devfork";
const link = directLink(origin, app);
afterEach(() => vi.unstubAllGlobals());

describe("Home account links", () => {
    it("carries only the target on the current network, including its port", () => {
        expect(directLink(origin + "/@chat/secret?answer=99#private", app)).toBe(origin + "/#settings/apps/install/devfork");
        const { pathname, hash } = new URL(link);
        expect(directAt(hash)).toBe(app);
        const at = settingsAt(pathname, hash)!;
        expect(at).toEqual({ word: "apps" });
        expect(shownFor(at, true, false).section).toBe("apps");
        expect(shownFor(at, false, true).section).toBe("role");
        expect(settingsAt("/@chat/", hash)).toBeUndefined();
    });

    it("accepts one canonical app name and rejects links containing instructions", () => {
        for (const name of ["", "DEV", "@dev", "dev-", "%64ev", "dev/open", "dev?add", "dev#more", "//other.test", "appstore", "supervisor", "home", "x".repeat(25)]) {
            expect(directAccount(name), name).toBe(false);
            expect(() => directLink(origin, name)).toThrow();
            expect(settingsAt("/", "#settings/apps/install/" + name)).toBeUndefined();
        }
    });
});

// Only the controls in a review are needed. A click goes through the
// same handlers as in the page, with the network answer under test control.
function review(start: string[] = []) {
    const url = new URL(link);
    vi.stubGlobal("location", url);
    const copy = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText: copy } });
    const grid = new Set(start);
    let answer!: (said: "exists" | "none" | undefined) => void;
    const standing = vi.fn<AddDoings["standing"]>(() => new Promise(resolve => { answer = resolve; }));
    const press = new Map<string, { onclick?(): void; disabled?: boolean }>();
    const add = vi.fn((name: string) => { grid.add(name); });
    const open = vi.fn();
    const remove = vi.fn((name: string) => grid.delete(name));
    const navigate = vi.fn();
    let may: May = "yes";
    let full = false;
    let current = true;
    const view = directApps({
        add: { standing, add, isAccount: directAccount, has: name => grid.has(name), may: () => may, full: () => full, again: vi.fn() },
        names: () => [...grid], current: () => current, draw, open, remove, navigate,
    });
    function draw() {
        press.clear();
        view.rows((tag, _attrs, ...kids) => {
            const element = { isConnected: true } as unknown as HTMLElementTagNameMap[typeof tag];
            if (tag === "button") press.set(String(kids[0]), element as unknown as { onclick?(): void });
            return element;
        });
    }
    function click(label: string) {
        const button = press.get(label);
        if (!button) throw Error("Missing " + label);
        if (!button.disabled) button.onclick?.();
    }
    draw();
    return {
        add, open, remove, copy, navigate, grid, click, standing, view, url,
        disable: () => { may = "no-network"; },
        fill: () => { full = true; },
        leave: () => { current = false; },
        reply: async (said: "exists" | "none" | undefined = "exists") => {
            answer(said);
            await Promise.resolve();
            await Promise.resolve();
        },
    };
}

describe("Reviewing an app on Home", () => {
    it("needs a press, one chain answer and a separate Open, all on the same grid", async () => {
        const r = review();
        expect(r.standing).not.toHaveBeenCalled();
        expect(r.add).not.toHaveBeenCalled();
        r.click("Add @devfork");
        r.click("Add @devfork");
        expect(r.standing).toHaveBeenCalledWith(app);
        expect(r.standing).toHaveBeenCalledTimes(1);
        expect(r.add).not.toHaveBeenCalled();
        await r.reply();
        expect(r.add).toHaveBeenCalledWith(app);
        expect(r.open).not.toHaveBeenCalled();
        r.click("Open");
        expect(r.open).toHaveBeenCalledWith(app);
        r.click("Remove");
        expect(r.remove).toHaveBeenCalledWith(app);
        expect(r.grid.size).toBe(0);
    });
    it("lets an installed app be shared without opening it or changing the account", () => {
        const r = review([app]);
        r.click("Copy link");
        expect(r.copy).toHaveBeenCalledWith(link);
        expect(r.standing).not.toHaveBeenCalled();
        expect(r.add).not.toHaveBeenCalled();
        expect(r.open).not.toHaveBeenCalled();
    });
    it("never adds on a missing account", async () => {
        const r = review();
        r.click("Add @devfork");
        await r.reply("none");
        expect(r.add).not.toHaveBeenCalled();
    });
    it("discards a late answer after a change in account, view, connection, list or role", async () => {
        for (const change of ["identity", "view", "route", "connection", "full", "installed"]) {
            const r = review();
            r.click("Add @devfork");
            if (change === "identity") r.view.clear();
            if (change === "view") r.leave();
            if (change === "route") r.url.hash = "#settings/apps/install/another";
            if (change === "connection") r.disable();
            if (change === "full") r.fill();
            if (change === "installed") r.grid.add(app);
            await r.reply();
            expect(r.add, change).not.toHaveBeenCalled();
            expect(r.open, change).not.toHaveBeenCalled();
        }
    });
});
