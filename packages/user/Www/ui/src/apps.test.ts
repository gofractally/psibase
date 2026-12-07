// @vitest-environment happy-dom
// The apps section of the landing page (gofractally/psibase#2438): what it
// draws from what the client plugin answers, with the plugin faked at its
// API. No browser, no node, no chain.
import { beforeEach, describe, expect, it } from "vitest";

import { type AppsPlugin, type NetworkApp, addressOf, drawApps, showApps } from "./apps";

const WHERE = { protocol: "https:", host: "www.apps.lvh.me:8751" };

const ALL: NetworkApp[] = [
    { app: "ipfs", name: "Files", about: "Keep files and folders on the network, and share them by a link." },
    { app: "favor", name: "Favor", about: "Pay people through credit you and they give each other." },
    { app: "exchange", name: "Exchange", about: "Trade tokens with other accounts, at prices you set." },
    { app: "contacts", name: "Contacts", about: "Accounts you gave a name of your own, kept on this device." },
    { app: "profiles", name: "Profile", about: "Your name and picture, as other accounts see them." },
];

type State = { status: string; user: string; session: number };

/** The plugin as the page has it: answers `apps` with what is installed for whoever is signed in. */
const fake = (installed: NetworkApp[], first: State) => {
    let handler: ((state: State) => void) | undefined;
    let state = first;
    const calls: string[] = [];
    let fail = false;
    const plugin: AppsPlugin = {
        call: async (method) => {
            calls.push(method);
            if (fail) throw new Error("unavailable");
            // As the plugin does: nobody signed in, none.
            return { edges: (state.user ? installed : []).map((node) => ({ node })) };
        },
        onState: (h) => {
            handler = h;
            h(state);
            return () => (handler = undefined);
        },
    };
    return {
        plugin,
        calls,
        set: (next: State) => {
            state = next;
            handler?.(next);
        },
        failing: (on: boolean) => (fail = on),
    };
};

const settle = () => new Promise((done) => setTimeout(done, 0));

let section: HTMLElement;
const tiles = () => [...section.querySelectorAll<HTMLAnchorElement>("a[data-network-app]")];

beforeEach(() => {
    document.body.innerHTML = `<section id="network-apps" hidden><h2>Apps on this network</h2><div class="grid" data-network-apps></div></section>`;
    section = document.getElementById("network-apps")!;
});

describe("the apps section", () => {
    it("shows a tile for each installed app: its name, one line, and a link made from the page's own host", async () => {
        const { plugin } = fake(ALL, { status: "live", user: "alice", session: 1 });
        showApps(plugin, section, WHERE);
        await settle();
        expect(section.hidden).toBe(false);
        expect(tiles().map((a) => a.dataset.networkApp)).toEqual(["ipfs", "favor", "exchange", "contacts", "profiles"]);
        expect(tiles().map((a) => a.querySelector("h3")!.textContent)).toEqual(["Files", "Favor", "Exchange", "Contacts", "Profile"]);
        expect(tiles().map((a) => a.getAttribute("href"))).toEqual([
            "https://ipfs.apps.lvh.me:8751/",
            "https://favor.apps.lvh.me:8751/",
            "https://exchange.apps.lvh.me:8751/",
            "https://contacts.apps.lvh.me:8751/",
            "https://profiles.apps.lvh.me:8751/",
        ]);
        for (const [i, a] of tiles().entries()) {
            expect(a.querySelector(".about")!.textContent).toBe(ALL[i].about);
            expect(a.querySelector(".sub")!.textContent).toBe(`${ALL[i].app}.apps.lvh.me`);
        }
    });

    it("does not show an app that is not installed", async () => {
        const { plugin } = fake(ALL.filter((a) => a.app !== "favor"), { status: "live", user: "alice", session: 1 });
        showApps(plugin, section, WHERE);
        await settle();
        expect(tiles().map((a) => a.dataset.networkApp)).toEqual(["ipfs", "exchange", "contacts", "profiles"]);
    });

    it("is not there at all when none is installed", async () => {
        const { plugin } = fake([], { status: "live", user: "alice", session: 1 });
        showApps(plugin, section, WHERE);
        await settle();
        expect(section.hidden).toBe(true);
        expect(tiles()).toEqual([]);
    });

    it("shows nothing, and asks nothing, when nobody is signed in", async () => {
        const { plugin, calls } = fake(ALL, { status: "live", user: "", session: 1 });
        showApps(plugin, section, WHERE);
        await settle();
        expect(section.hidden).toBe(true);
        expect(tiles()).toEqual([]);
        expect(calls).toEqual([]);
    });

    it("waits for the plugin, then reads once; reads again for another account; goes when they sign out", async () => {
        const { plugin, calls, set } = fake(ALL, { status: "starting", user: "", session: 0 });
        showApps(plugin, section, WHERE);
        await settle();
        expect(calls).toEqual([]);
        expect(section.hidden).toBe(true);
        set({ status: "live", user: "alice", session: 1 });
        await settle();
        expect(tiles()).toHaveLength(5);
        // The same session said again (stale, live): not read again.
        set({ status: "stale", user: "alice", session: 1 });
        set({ status: "live", user: "alice", session: 1 });
        await settle();
        expect(calls).toEqual(["apps"]);
        set({ status: "live", user: "bob", session: 2 });
        await settle();
        expect(calls).toEqual(["apps", "apps"]);
        expect(tiles()).toHaveLength(5);
        set({ status: "live", user: "", session: 3 });
        await settle();
        expect(section.hidden).toBe(true);
        expect(tiles()).toEqual([]);
    });

    it("shows nothing when the plugin cannot be asked, and asks a few times more", async () => {
        const { plugin, failing, calls } = fake(ALL, { status: "live", user: "alice", session: 1 });
        failing(true);
        showApps(plugin, section, WHERE, [1, 1]);
        await new Promise((done) => setTimeout(done, 30));
        expect(section.hidden).toBe(true);
        expect(calls).toEqual(["apps", "apps", "apps"]);
    });

    it("shows the apps when a read that failed is made again and answers", async () => {
        const { plugin, failing, calls } = fake(ALL, { status: "live", user: "alice", session: 1 });
        failing(true);
        showApps(plugin, section, WHERE, [5, 5]);
        await settle();
        expect(section.hidden).toBe(true);
        failing(false);
        await new Promise((done) => setTimeout(done, 30));
        expect(tiles()).toHaveLength(5);
        expect(calls).toEqual(["apps", "apps"]);
    });

    it("makes no link from anything but an account's name", () => {
        expect(addressOf("ipfs", WHERE)).toBe("https://ipfs.apps.lvh.me:8751/");
        for (const bad of ["evil.example", "a/b", "ipfs.evil.example/", "//evil", "Ipfs", "", "a b", "x@y", "ipfs-"])
            expect(addressOf(bad, WHERE)).toBeUndefined();
        drawApps(
            section,
            [
                { app: "evil.example/x", name: "Files", about: "…" },
                { app: "profiles", name: "Profile", about: "…" },
            ],
            WHERE,
        );
        expect(tiles().map((a) => a.getAttribute("href"))).toEqual(["https://profiles.apps.lvh.me:8751/"]);
    });

    it("writes what the plugin says as text, never as markup", () => {
        drawApps(section, [{ app: "ipfs", name: "<img src=x>", about: "<b>bold</b>" }], WHERE);
        expect(section.querySelector("img")).toBeNull();
        expect(section.querySelector("b")).toBeNull();
        expect(tiles()[0].querySelector("h3")!.textContent).toBe("<img src=x>");
    });
});
