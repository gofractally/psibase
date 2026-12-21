// @vitest-environment happy-dom
//
// THE APPROVAL PAGE (approve.html, src/approve.ts) over the plugin mocked at the pages' contract: what it draws is
// what its watches are answered (the request by its id; for a suggestion, whether that account is a contact; for a
// pick, the list), and what a press becomes as a call of the plugin. It reads nothing.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Asking } from "@/lib/plugin";
import { FakePlugin } from "@/test/fake-plugin";

const made = vi.hoisted(() => ({ plugin: undefined as unknown }));
vi.mock("@/lib/live", () => ({ livePlugin: () => made.plugin }));

const body = /<body[^>]*>([\s\S]*?)<script/.exec(fs.readFileSync(path.resolve(__dirname, "../approve.html"), "utf8"))![1];
const settle = async () => {
    for (let i = 0; i < 10; i++) await new Promise((done) => setTimeout(done, 0));
};
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const asking = (what: string, text = ""): Asking => ({ id: "r1", app: "shop", origin: "shop", what, text, asked_at: 1_796_385_600 });
const choices = () => Array.from(at("choices").querySelectorAll("button"), (button) => button.dataset.account);

/** The page, opened for the request `r1` of `plugin`. */
const open = async (plugin: FakePlugin, search = "?request=r1") => {
    made.plugin = plugin;
    document.body.innerHTML = body;
    window.history.replaceState(null, "", `/approve.html${search}`);
    vi.resetModules();
    // The sheet is in Home's window: a frame of another page. (What it does at the top of a tab: approve-entry.test.ts.)
    Object.defineProperty(window, "top", { configurable: true, value: {} });
    await import("./approve");
    await settle();
};
const alice = () => new FakePlugin("alice").has("carol", "Aunt Carol").has("bob", "Buddy");

beforeEach(() => {
    document.body.innerHTML = "";
});

describe("a suggestion of a contact", () => {
    it("is asked once it is known whether the account is a contact, and adding is one call", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        plugin.waiting = [asking("add", "erin\nRin\n/")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1", "contact erin"]);
        expect(at("title").textContent).toBe("Add @erin as a contact?");
        expect(at<HTMLInputElement>("called").value).toBe("Rin");
        at("add").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_suggestion", args: { id: "r1", add: true, nickname: "Rin" } }]);
        // Decided: what the watches say from here on (the request is gone) is not drawn over it.
        expect(at("about").textContent).toBe("They are one of your contacts.");
        expect(at("title").textContent).toBe("Add @erin as a contact?");
        expect(at("add").hidden).toBe(true);
    });

    it("says they are a contact already, also when they become one elsewhere while the page is open", async () => {
        const plugin = alice();
        plugin.waiting = [asking("add", "erin\nRin\n/")];
        await open(plugin);
        expect(at("add").textContent).toBe("Add contact");
        plugin.has("erin");
        plugin.push();
        await settle();
        expect(at("title").textContent).toBe("@erin is one of your contacts");
        expect(at("add").textContent).toBe("OK");
        expect(plugin.calls).toEqual([]);
    });

    it("keeps the question open with the plugin's sentence when it was not done", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        plugin.waiting = [asking("add", "erin\nBuddy\n/")];
        await open(plugin);
        at("add").click();
        await settle();
        expect(at("status").textContent).toBe("You already call bob “Buddy”. A nickname is one contact's.");
        expect([at("title").textContent, at("add").hidden, at<HTMLButtonElement>("add").disabled]).toEqual(["Add @erin as a contact?", false, false]);
    });
});

describe("a request that is not waiting", () => {
    it("is said so: nothing waits under that id, or it was answered elsewhere while the page was open", async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        expect(at("title").textContent).toBe("Let the shop app look up names in your contacts?");
        plugin.waiting = [];
        plugin.push();
        await settle();
        expect(at("title").textContent).toBe("Nothing waits here");
        expect([at("add").hidden, at("skip").hidden]).toEqual([true, true]);
        expect(plugin.calls).toEqual([]);
    });

    it("an answer that could not be read is said in its words", async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        plugin.fail("request r1", "Contacts was updated. Reload this page.");
        expect(at("status").textContent).toBe("Contacts was updated. Reload this page.");
    });
});

describe("an app that wants to look up names", () => {
    it("is allowed or not with one call", async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1"]);
        at("skip").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_request", args: { id: "r1", allow: false } }]);
        expect(at("about").textContent).toBe("Not allowed. Nothing was kept.");
    });
});

describe("an app that wants one contact", () => {
    it("is offered the list as it is watched: who is added elsewhere is there by themselves, and more when asked for", async () => {
        const plugin = new FakePlugin("alice");
        for (let i = 0; i < 25; i++) plugin.has(`friend${String(i).padStart(2, "0")}`);
        plugin.waiting = [asking("pick")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1", "list 0 20 null"]);
        expect(choices()).toHaveLength(20);
        expect(at("more-choices").hidden).toBe(false);
        plugin.has("aaron");
        plugin.push();
        await settle();
        expect(choices()[0]).toBe("aaron");
        at("more-choices").click();
        await settle();
        expect([plugin.open(), choices().length, at("more-choices").hidden]).toEqual([["request r1", "list 0 40 null"], 26, true]);
        at("choices").querySelector<HTMLButtonElement>('[data-account="friend03"]')!.click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "choose", args: { id: "r1", account: "friend03" } }]);
        expect(at("about").textContent).toBe("The shop app is given @friend03.");
    });
});

describe("whose question it is", () => {
    it("nobody signed in, or another account than the request is for: nothing is watched and nothing asked", async () => {
        const nobody = new FakePlugin("");
        nobody.waiting = [asking("resolve")];
        await open(nobody);
        expect([at("about").textContent, nobody.open(), nobody.calls]).toEqual(["Sign in first.", [], []]);
        const other = alice();
        other.waiting = [asking("resolve")];
        await open(other, "?request=r1&user=bob");
        expect([at("about").textContent, other.opened, other.calls]).toEqual(["This question is for @bob. You are signed in as @alice.", [], []]);
    });
});
