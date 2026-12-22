// @vitest-environment happy-dom
//
// THE WELCOME PAGE (welcome.html, src/welcome.ts) over the plugin mocked at the pages' contract: whether the
// inviter is a contact already is what its one watch says, now and when that changes; adding is one call.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, expect, it, vi } from "vitest";

import { FakePlugin } from "@/test/fake-plugin";

const made = vi.hoisted(() => ({ plugin: undefined as unknown, opened: [] as string[] }));
vi.mock("@/lib/live", () => ({ livePlugin: () => made.plugin }));
// (The page is played as a frame of Home's, where it stays: `onlyInHome` answers false. That it leaves at the top of
// a tab, and starts nothing there, is welcome-entry.test.ts, with the library's own `onlyInHome`.)
vi.mock("@psibase/common-lib", () => ({
    onlyInHome: () => false,
    dock: { app: "contacts", ready: Promise.resolve({}), open: (app: string, path: string) => void made.opened.push(`${app}${path}`) },
}));
// (Who invited the account is the invite's own record, read and tested apart: invited.ts.)
vi.mock("./invited", () => ({ invitedBy: async () => ({ inviter: "bob" }) }));

const body = /<body[^>]*>([\s\S]*?)<script/.exec(fs.readFileSync(path.resolve(__dirname, "../welcome.html"), "utf8"))![1];
const settle = async () => {
    for (let i = 0; i < 10; i++) await new Promise((done) => setTimeout(done, 0));
};
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const open = async (plugin: FakePlugin) => {
    made.plugin = plugin;
    made.opened.length = 0;
    document.body.innerHTML = body;
    window.history.replaceState(null, "", "/welcome.html?inviter=bob&invite=7");
    vi.resetModules();
    await import("./welcome");
    await settle();
};

beforeEach(() => {
    document.body.innerHTML = "";
});

it("offers the inviter as a contact, and adding them is one call that ends the step", async () => {
    const plugin = new FakePlugin("alice");
    plugin.accounts.add("bob");
    await open(plugin);
    expect(plugin.opened).toEqual(["contact bob"]);
    expect([at("title").textContent, at("add").hidden, at("skip").textContent]).toEqual(["Add @bob as a contact?", false, "Not now"]);
    at("add").click();
    await settle();
    expect(plugin.calls).toEqual([{ method: "add", args: { account: "bob", nickname: "", note: "" } }]);
    expect(made.opened).toEqual(["contacts/"]);
    // (What the page says of them meanwhile is what the watch said: they are a contact now.)
    expect(at("title").textContent).toBe("@bob is one of your contacts");
});

it("says they are a contact where the watch says so, at the start or by itself later", async () => {
    const plugin = new FakePlugin("alice").has("bob", "", "", { avatar: "/avatar/bob?v=7" });
    await open(plugin);
    expect([at("title").textContent, at("add").hidden, at("skip").textContent]).toEqual(["@bob is one of your contacts", true, "Continue"]);
    const later = new FakePlugin("alice");
    await open(later);
    expect(at("add").hidden).toBe(false);
    later.has("bob");
    later.push();
    await settle();
    expect([at("title").textContent, at("add").hidden]).toEqual(["@bob is one of your contacts", true]);
    expect(later.calls).toEqual([]);
});

it("keeps the question with the plugin's sentence when adding was not done", async () => {
    const plugin = new FakePlugin("alice");
    await open(plugin);
    at("add").click();
    await settle();
    expect(at("status").textContent).toBe("There is no account named bob on this network.");
    expect([at<HTMLButtonElement>("add").disabled, made.opened]).toEqual([false, []]);
});
