// @vitest-environment happy-dom
//
// The "Apps" section over the plugin mocked at its API: what is listed,
// what each press asks of the plugin, and that the list is read again when
// the plugin says the apps changed.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";

import { FakePlugin } from "@/test/fake-plugin";

import { AppsSection } from "./apps-section";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | undefined;
let host: HTMLElement | undefined;

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, user: string | undefined = plugin.user) => {
    host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<AppsSection plugin={plugin} user={user} />));
    await settle();
};
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const text = (id: string) => (at(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
const press = async (id: string) => {
    const el = at(id);
    expect(el, id).toBeTruthy();
    await act(async () => { el!.click(); });
    await settle();
};
/** Types into a field React controls. */
const type = async (id: string, value: string) => {
    const el = at<HTMLInputElement | HTMLSelectElement>(id)!;
    expect(el, id).toBeTruthy();
    const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    await act(async () => {
        Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
        el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
    });
};

afterEach(async () => {
    await act(async () => root?.unmount());
    host?.remove();
    root = undefined;
    document.body.innerHTML = "";
});

const some = () =>
    new FakePlugin("alice")
        .app("shop", { quota: 65536, used: 12288 })
        .app("home", { quota: 16384, used: 300, by_default: true })
        .app("dock", { granted: false, quota: 0, used: 0, ended: true });

describe("the Apps section", () => {
    it("is not there for nobody, and asks nothing", async () => {
        const plugin = some();
        await show(plugin, "");
        expect(at("apps-section")).toBeNull();
        expect(plugin.made("app_folders")).toEqual([]);
    });

    it("says in one line that no app keeps files", async () => {
        await show(new FakePlugin("alice"));
        expect(at("apps-section")).toBeTruthy();
        expect(text("apps-empty")).toBe("No app keeps files for you.");
    });

    it("lists each app with what it uses, the network's own and a stopped one among them", async () => {
        await show(some());
        const rows = Array.from(document.querySelectorAll<HTMLElement>('[data-testid^="app-row-"]'), (el) => el.dataset.app);
        expect(rows).toEqual(["dock", "home", "shop"]);
        expect(text("app-usage-shop")).toBe("12.0 KB of 64.0 KB used");
        expect(at("app-note-shop")).toBeNull();
        expect(text("app-usage-home")).toBe("300 bytes of 16.0 KB used");
        expect(text("app-note-home")).toMatch(/^Given by the network for its settings/);
        // The network's default is ended like any other.
        expect(at("app-stop-home")).toBeTruthy();
        expect(at("app-delete-home")).toBeTruthy();
        expect(at("app-quota-home")).toBeTruthy();
        // A stopped one: only the way back.
        expect(text("app-usage-dock")).toBe("Nothing kept");
        expect(text("app-note-dock")).toMatch(/^Stopped by you/);
        expect(at("app-allow-dock")).toBeTruthy();
        expect(at("app-stop-dock")).toBeNull();
        expect(at("app-quota-dock")).toBeNull();
        expect(at("app-delete-dock")).toBeNull();
        expect(at("app-allow-shop")).toBeNull();
    });

    it("stops an app and keeps its files", async () => {
        const plugin = some();
        await show(plugin);
        await press("app-stop-shop");
        expect(plugin.made("app_end")).toEqual([{ app: "shop", delete: false }]);
        expect(text("app-usage-shop")).toBe("12.0 KB kept");
        expect(at("app-allow-shop")).toBeTruthy();
        expect(at("app-stop-shop")).toBeNull();
    });

    it("stops the network's default, which stays listed to be given back", async () => {
        const plugin = some();
        await show(plugin);
        await press("app-stop-home");
        expect(plugin.made("app_end")).toEqual([{ app: "home", delete: false }]);
        expect(text("app-note-home")).toMatch(/^Stopped by you/);
        expect(at("app-allow-home")).toBeTruthy();
    });

    it("asks before it stops an app and deletes its files", async () => {
        const plugin = some();
        await show(plugin);
        await press("app-delete-shop");
        expect(plugin.made("app_end")).toEqual([]);
        expect(text("app-delete-dialog")).toContain("Stop shop and delete its files?");
        expect(text("app-delete-dialog")).toContain("(12.0 KB)");
        // Kept: nothing is asked of the plugin.
        const keep = Array.from(at("app-delete-dialog")!.querySelectorAll("button")).find((b) => b.textContent?.trim() === "Keep");
        await act(async () => { keep!.click(); });
        await settle();
        expect(at("app-delete-dialog")).toBeNull();
        expect(plugin.made("app_end")).toEqual([]);
        expect(at("app-row-shop")).toBeTruthy();
        // Confirmed: one call, with its files.
        await press("app-delete-shop");
        await press("confirm-app-delete");
        expect(plugin.made("app_end")).toEqual([{ app: "shop", delete: true }]);
        expect(at("app-delete-dialog")).toBeNull();
        expect(at("app-row-shop")).toBeNull();
    });

    it("changes a quota from a number of KB or MB", async () => {
        const plugin = some();
        await show(plugin);
        expect(at("app-quota-form-shop")).toBeNull();
        await press("app-quota-shop");
        expect(at<HTMLInputElement>("app-quota-amount-shop")!.value).toBe("64");
        expect(at<HTMLSelectElement>("app-quota-unit-shop")!.value).toBe("KB");
        await type("app-quota-amount-shop", "2");
        await type("app-quota-unit-shop", "MB");
        await press("app-quota-save-shop");
        expect(plugin.made("app_set_quota")).toEqual([{ app: "shop", quota: 2097152 }]);
        expect(at("app-quota-form-shop")).toBeNull();
        expect(text("app-usage-shop")).toBe("12.0 KB of 2.0 MB used");
    });

    it("takes no quota under 1 KB or over 1 TB, and says why", async () => {
        const plugin = some();
        await show(plugin);
        await press("app-quota-shop");
        await type("app-quota-amount-shop", "0");
        await press("app-quota-save-shop");
        expect(text("app-quota-fault-shop")).toBe("The least an app can be given is 1 KB.");
        await type("app-quota-amount-shop", "");
        await press("app-quota-save-shop");
        expect(text("app-quota-fault-shop")).toBe("Give an amount.");
        await type("app-quota-unit-shop", "MB");
        await type("app-quota-amount-shop", "1048577");
        await press("app-quota-save-shop");
        expect(text("app-quota-fault-shop")).toBe("The most an app can be given is 1 TB.");
        expect(plugin.made("app_set_quota")).toEqual([]);
        expect(at("app-quota-form-shop")).toBeTruthy();
        // The bounds themselves are taken.
        await type("app-quota-amount-shop", "1048576");
        await press("app-quota-save-shop");
        expect(plugin.made("app_set_quota")).toEqual([{ app: "shop", quota: 1099511627776 }]);
    });

    it("allows a stopped app again: with what it had, or 64 KB", async () => {
        const plugin = some().app("notes", { quota: 4096, used: 10 });
        await show(plugin);
        // Never seen allowed here: 64 KB.
        await press("app-allow-dock");
        // Seen with 4 KB, stopped, allowed again: 4 KB.
        await press("app-stop-notes");
        await press("app-allow-notes");
        expect(plugin.made("app_set_quota")).toEqual([
            { app: "dock", quota: 65536 },
            { app: "notes", quota: 4096 },
        ]);
        expect(text("app-usage-dock")).toBe("0 bytes of 64.0 KB used");
        expect(at("app-stop-dock")).toBeTruthy();
        expect(text("app-usage-notes")).toBe("10 bytes of 4.0 KB used");
    });

    it("lists again when the plugin says the apps changed", async () => {
        const plugin = some();
        await show(plugin);
        expect(at("app-row-market")).toBeNull();
        const asked = plugin.made("app_folders").length;
        plugin.app("market", { quota: 1048576, used: 2048 });
        await act(async () => plugin.appsChanged());
        await settle();
        expect(plugin.made("app_folders").length).toBe(asked + 1);
        expect(text("app-usage-market")).toBe("2.0 KB of 1.0 MB used");
    });

    it("says next to the row why something was not done", async () => {
        const plugin = some();
        await show(plugin);
        plugin.failing.set("app_end", "insufficient resource balance");
        await press("app-stop-shop");
        expect(text("app-fault-shop")).toBe("Your account does not have enough fuel to pay for this.");
        expect(at("app-fault-home")).toBeNull();
        // Still allowed, and the next press clears what was said.
        expect(at("app-stop-shop")).toBeTruthy();
        plugin.failing.set("app_set_quota", "the network is busy");
        await press("app-quota-shop");
        await press("app-quota-save-shop");
        expect(text("app-fault-shop")).toBe("The network is busy.");
        expect(at("app-quota-form-shop")).toBeTruthy();
        await press("app-stop-shop");
        expect(at("app-fault-shop")).toBeNull();
    });

    it("says so where the list cannot be read, and reads it again when asked", async () => {
        const plugin = some();
        plugin.failing.set("app_folders", "timed out");
        await show(plugin);
        expect(text("apps-failure")).toContain("The apps could not be read: Timed out.");
        const again = at("apps-failure")!.querySelector("button");
        await act(async () => { again!.click(); });
        await settle();
        expect(at("apps-failure")).toBeNull();
        expect(at("app-row-shop")).toBeTruthy();
    });
});
