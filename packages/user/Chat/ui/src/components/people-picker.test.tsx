// @vitest-environment happy-dom
//
// NAMES IN CONTACTS, in "New message": Contacts' question is raised by the
// person's own press and by nothing else (2026-12-12: a new account's first
// key put Contacts' sheet over the page, and that sheet had no button).
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { createMemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { App, routes } from "@/app";
import { type Vault, vaultSeedStore } from "@/identity";
import { NO_MEDIA } from "@/rtc/none";
import type { Rtc } from "@/rtc/types";
import { FakePlugin } from "@/test/fake-plugin";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const vault: Vault = { seal: async (_name, bytes) => new Uint8Array([0x5e, ...bytes]), unseal: async (_name, sealed) => sealed.slice(1) };
const rtc: Rtc = {
    start: () => () => undefined,
    startCall: async () => "",
    accept: async () => undefined,
    decline: async () => undefined,
    hangup: async () => undefined,
    setMuted: () => undefined,
    setCamera: () => undefined,
    setScreen: () => undefined,
    access: () => ({ microphone: "ok", camera: "ok", screen: "ok" }),
    media: () => NO_MEDIA,
    route: () => null,
    subscribe: () => () => undefined,
    attach: () => () => undefined,
};

let root: Root;
const settle = async (rounds = 20) => {
    for (let i = 0; i < rounds; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const proceed = vi.fn();
const show = async (plugin: FakePlugin) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    const router = createMemoryRouter(routes, { initialEntries: ["/new"] });
    const stores = new Map<string, ReturnType<typeof vaultSeedStore>>();
    const seeds = (user: string) => stores.get(user) ?? stores.set(user, vaultSeedStore(plugin, vault, user)).get(user)!;
    await act(async () => root.render(<App plugin={plugin} reads={plugin} rtc={rtc} router={router} seeds={seeds} onProceed={proceed} />));
    await settle();
    return router;
};
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const text = (el: Element | null) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const people = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="person"]'), (p) => p.dataset.person);
const type = async (value: string) => {
    const input = find<HTMLInputElement>("people-filter")!;
    await act(async () => {
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const press = async (el: Element | null) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};

/** alice, new to Chat: nobody she talks to. Her Contacts call erin "sis"; Chat is not allowed to look names up yet. */
const fresh = () => {
    const plugin = new FakePlugin("alice").ready().account("erin", "Erin Vale");
    plugin.book.set("sis", "erin");
    plugin.lookup = "ask";
    return plugin;
};

beforeEach(() => {
    document.body.innerHTML = "";
    proceed.mockClear();
    window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
});
afterEach(async () => {
    await act(async () => root.unmount());
});

describe("names in Contacts", () => {
    it("asks Contacts nothing when the sheet opens or a name is typed, and offers one button", async () => {
        const plugin = fresh();
        await show(plugin);
        expect(find("contacts-search")).toBeNull();
        await type("s");
        await type("si");
        await type("sis");
        expect(plugin.made("people_in_contacts")).toEqual([]);
        expect(people()).toEqual([]);
        expect(text(find("contacts-search"))).toBe("Search my contacts for “sis”");
        expect(find("people-none")).toBeNull();
        expect(text(find("person-gone"))).toBe("No such account: nobody on this network has the account name “sis”. Check the spelling; an account name is typed exactly.");
        // The exact account name is found with no Contacts at all.
        await type("erin");
        expect(people()).toEqual(["erin"]);
        expect(plugin.made("people_in_contacts")).toEqual([]);
    });

    it("the press asks; allowed, the nickname is found, and from then as it is typed, with no button", async () => {
        const plugin = fresh();
        await show(plugin);
        await type("sis");
        await press(find("contacts-search"));
        expect(plugin.made("people_in_contacts")).toEqual([{ filter: "sis" }]);
        expect(people()).toEqual(["erin"]);
        expect(find("contacts-search")).toBeNull();
        await type("");
        expect(people()).toEqual(["alice"]);
        await type("sis");
        expect(find("person-gone")).toBeNull();
        expect(people()).toEqual(["erin"]);
        expect(plugin.made("people_in_contacts")).toHaveLength(1);
        expect(find("contacts-search")).toBeNull();
    });

    it("after Not now it says so, offers nothing again in the session, and the exact name still works", async () => {
        const plugin = fresh();
        plugin.contactsAnswer = "declined";
        const router = await show(plugin);
        await type("sis");
        await press(find("contacts-search"));
        expect(text(find("contacts-refused"))).toContain("you answered “Not now” in Contacts");
        expect(find("contacts-search")).toBeNull();
        expect(find("contacts-again")).toBeNull();
        await type("sister");
        expect(find("contacts-search")).toBeNull();
        await type("erin");
        expect(people()).toEqual(["erin"]);
        // Another "New message" of the same session: still not offered, still not asked.
        await act(async () => { await router.navigate("/"); });
        await act(async () => { await router.navigate("/new"); });
        await settle();
        await type("sis");
        expect(find("contacts-search")).toBeNull();
        expect(text(find("contacts-refused"))).toContain("Not now");
        expect(plugin.made("people_in_contacts")).toHaveLength(1);
    });

    it("a question closed without an answer is said in Contacts' words, with a button that asks again", async () => {
        const plugin = fresh();
        plugin.contactsAnswer = "put-off";
        await show(plugin);
        await type("sis");
        await press(find("contacts-search"));
        expect(text(find("contacts-refused"))).toContain("whether chat may look up names in your contacts is yours to decide, in contacts");
        expect(find("contacts-search")).toBeNull();
        // Typing does not ask again; the button does.
        await type("si");
        await type("sis");
        expect(plugin.made("people_in_contacts")).toHaveLength(1);
        plugin.contactsAnswer = "allow";
        expect(text(find("contacts-again"))).toBe("Ask me again, and search for “sis”");
        await press(find("contacts-again"));
        expect(people()).toEqual(["erin"]);
        expect(find("contacts-refused")).toBeNull();
    });

    it("on a page of its own the one button goes to Contacts", async () => {
        const plugin = fresh();
        plugin.contactsAnswer = "hop";
        await show(plugin);
        await type("sis");
        await press(find("contacts-search"));
        await press(find("contacts-proceed"));
        expect(proceed).toHaveBeenCalledWith("hop-1");
    });

    it("an account already allowed is never offered the button: the nickname is found as typed", async () => {
        const plugin = fresh();
        plugin.lookup = "allowed";
        await show(plugin);
        await type("sis");
        expect(people()).toEqual(["erin"]);
        expect(find("contacts-search")).toBeNull();
        expect(plugin.made("people_in_contacts")).toEqual([]);
    });
});
