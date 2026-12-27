// @vitest-environment happy-dom
//
// THE APPROVAL PAGE (approve.html, src/approve.ts) over the plugin mocked at the pages' contract: what it draws is
// what its watches are answered (the request by its id; for a suggestion, whether that account is a contact; for a
// pick, the list), and what a press becomes as a call of the plugin. It reads nothing.
//
// THE FRAME THE PAGE IS SHOWN IN IS PLAYED (`frame`): how tall it is, how far the page stands scrolled in it, and so
// where the question's two buttons stand (happy-dom lays nothing out); a press is made at a height in it (`pressAt`)
// and goes to the button that stands there then, as a person's does. The clock is played too: a button takes a press
// only when the buttons have stood where they are for a moment (gofractally/psibase#2945), which `stand()` lets pass.
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { STANDING_MS } from "@psibase/common-lib";

import type { Asking } from "@/lib/plugin";
import { FakePlugin } from "@/test/fake-plugin";

const made = vi.hoisted(() => ({ plugin: undefined as unknown }));
vi.mock("@/lib/live", () => ({ livePlugin: () => made.plugin }));

const body = /<body[^>]*>([\s\S]*?)<script/.exec(fs.readFileSync(path.resolve(__dirname, "../approve.html"), "utf8"))![1];
const settle = async () => {
    for (let i = 0; i < 10; i++) await vi.advanceTimersByTimeAsync(0);
};
/** The moment the buttons have to stand before one takes a press. */
const stand = () => vi.advanceTimersByTimeAsync(STANDING_MS);
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const asking = (what: string, text = ""): Asking => ({ id: "r1", app: "shop", origin: "shop", what, text, asked_at: 1_796_385_600 });
const choices = () => Array.from(at("choices").querySelectorAll("button"), (button) => button.dataset.account);

/**
 * The frame, as it was seen of the Wallet's sheet (gofractally/psibase#2945): 508 tall under a page of 560, the page
 * scrolled by 52; made 53 taller, the page came back to its top and both buttons stood 52 lower, the first where the
 * second had been.
 */
const frame = { height: 508, scrolled: 52 };
/** Where the two buttons are in the PAGE (their tops; each is 48 tall, the second right under the first). */
const IN_PAGE = { add: 350, skip: 402 };
const TALL = 48;
/** The middle of the second button ("Not now") as the frame first shows it. */
const SKIP_FIRST = IN_PAGE.skip - 52 + TALL / 2;
const NOWHERE = { left: 0, top: 0, width: 0, height: 0 };
/** Which of the two stands at `y` in the frame now. */
const standsAt = (y: number): "add" | "skip" | undefined =>
    (["add", "skip"] as const).find((name) => {
        const { top, height } = at(name).getBoundingClientRect();
        return height > 0 && y >= top && y < top + height;
    });
/** A press on a button: one that is held is given nothing, as in a browser. */
const press = (button: HTMLButtonElement) => {
    if (!button.disabled) button.click();
};
/** A press at `y` in the frame: it goes to whatever stands there NOW. Says which button that was. */
const pressAt = (y: number) => {
    const name = standsAt(y);
    if (name) press(at<HTMLButtonElement>(name));
    return name;
};
/** Home makes the sheet as tall as the page said: the page comes back to its top. `told`: the window says so. */
const madeTaller = (told: boolean) => {
    frame.height = 561;
    frame.scrolled = 0;
    if (told) window.dispatchEvent(new Event("resize"));
};
/** [the first button is held, the second is]. */
const heldNow = () => [at<HTMLButtonElement>("add").disabled, at<HTMLButtonElement>("skip").disabled];

/** The page, opened for the request `r1` of `plugin`. */
const open = async (plugin: FakePlugin, search = "?request=r1") => {
    made.plugin = plugin;
    document.body.innerHTML = body;
    for (const name of ["add", "skip"] as const) {
        const button = at(name);
        button.getBoundingClientRect = () => (button.hidden ? NOWHERE : { left: 16, top: IN_PAGE[name] - frame.scrolled, width: 408, height: TALL }) as DOMRect;
    }
    window.history.replaceState(null, "", `/approve.html${search}`);
    vi.resetModules();
    await import("./approve");
    await settle();
};
const alice = () => new FakePlugin("alice").has("carol", "Aunt Carol").has("bob", "Buddy");

beforeEach(() => {
    // (The page's own clock too: the moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    document.body.innerHTML = "";
    frame.height = 508;
    frame.scrolled = 52;
    Object.defineProperty(window, "innerHeight", { configurable: true, get: () => frame.height });
    Object.defineProperty(window, "scrollY", { configurable: true, get: () => frame.scrolled });
});
afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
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
        await stand();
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
        await stand();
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
        await stand();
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
        // (More rows came: every button that answers is held again for the moment.)
        const friend = at("choices").querySelector<HTMLButtonElement>('[data-account="friend03"]')!;
        expect([friend.disabled, at<HTMLButtonElement>("skip").disabled]).toEqual([true, true]);
        press(friend);
        await settle();
        expect(plugin.calls).toEqual([]);
        await stand();
        press(at("choices").querySelector<HTMLButtonElement>('[data-account="friend03"]')!);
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

describe("the buttons that answer take a press only when they have stood still (gofractally/psibase#2945)", () => {
    const resolve = async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        expect([at("add").textContent, at("skip").textContent]).toEqual(["Allow", "Not now"]);
        return plugin;
    };

    // THE FAULT THIS CATCHES: a button that is live the instant it is drawn, and a "no" left live while the "yes" is
    // held. Planted: "Not now" held only while an answer is on its way (`skip.disabled = held` put after the loop in
    // `setLive`, approve.ts); seen red ("Not now" was drawn live at once), restored.
    it("neither button is live until the question has stood for the moment; then each is taken, once", async () => {
        const plugin = await resolve();
        expect(heldNow()).toEqual([true, true]);
        expect(pressAt(SKIP_FIRST)).toBe("skip");
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(heldNow()).toEqual([true, true]);
        expect(pressAt(SKIP_FIRST)).toBe("skip");
        expect(pressAt(SKIP_FIRST - 52)).toBe("add");
        expect(plugin.calls).toEqual([]);

        await vi.advanceTimersByTimeAsync(1);
        expect(heldNow()).toEqual([false, false]);
        expect(pressAt(SKIP_FIRST)).toBe("skip");
        // (A second press while the answer is on its way is not a second answer.)
        at("skip").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_request", args: { id: "r1", allow: false } }]);
        expect(at("about").textContent).toBe("Not allowed. Nothing was kept.");
    });

    it("after the moment the first button allows, once", async () => {
        const plugin = await resolve();
        await stand();
        expect(pressAt(SKIP_FIRST - 52)).toBe("add");
        at("add").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_request", args: { id: "r1", allow: true } }]);
    });

    // THE FAULT THIS CATCHES: the one that was seen. A sheet made taller after the first paint puts "Allow" where
    // "Not now" was, and a press on its way to "Not now" allows. Planted: the word "moved" not heeded (approve.ts,
    // what `standing` is given to tell: `setLive` run only at "still"); seen red (both buttons were still drawn live
    // the instant the sheet was made taller), restored.
    it("a sheet made taller after the first paint: a press at the second button's old place does nothing", async () => {
        const plugin = await resolve();
        await stand();
        expect(heldNow()).toEqual([false, false]);
        expect(standsAt(SKIP_FIRST)).toBe("skip");

        madeTaller(true);
        // What stands where "Not now" was is "Allow", and it takes no press; nor does "Not now", 52 lower.
        expect(standsAt(SKIP_FIRST)).toBe("add");
        expect(heldNow()).toEqual([true, true]);
        expect(pressAt(SKIP_FIRST)).toBe("add");
        expect(pressAt(SKIP_FIRST + 52)).toBe("skip");
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(heldNow()).toEqual([true, true]);
        expect(pressAt(SKIP_FIRST)).toBe("add");
        await settle();
        expect(plugin.calls).toEqual([]);

        // It has stood for the moment: live again, and "Not now" is taken where it now stands.
        await vi.advanceTimersByTimeAsync(1);
        expect(heldNow()).toEqual([false, false]);
        expect(pressAt(SKIP_FIRST + 52)).toBe("skip");
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_request", args: { id: "r1", allow: false } }]);
    });

    // THE FAULT THIS CATCHES: a move in the same instant as the press, before any event of it was told: the button
    // still looks live, and only a look at the press itself sees that it has moved. Planted: `if (!stood.still())
    // return setLive();` taken out of `answer` (approve.ts); seen red (`answer_request` with `allow: true` was
    // called: the press meant for "Not now" allowed), restored.
    it("a move in the same instant as the press, told by no event yet: the press is not taken", async () => {
        const plugin = await resolve();
        await stand();
        madeTaller(false);
        expect(heldNow()).toEqual([false, false]);
        expect(pressAt(SKIP_FIRST)).toBe("add");
        await settle();
        expect(plugin.calls).toEqual([]);
        // And it is drawn held from that press on, for the moment.
        expect(heldNow()).toEqual([true, true]);
        await stand();
        expect(heldNow()).toEqual([false, false]);
    });

    // THE FAULT THIS CATCHES: an answer given from the keyboard while the buttons are held (Enter in the nickname's
    // field adds the contact, as "Add contact" does). Planted: the look at the press taken out of `answer`
    // (approve.ts); seen red (the contact was added by an Enter in the instant of a move), restored.
    it("Enter in the nickname's field is the first button's press: not taken within the moment", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        plugin.waiting = [asking("add", "erin\nRin\n/")];
        await open(plugin);
        const enter = () => at("called").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
        enter();
        await settle();
        expect(plugin.calls).toEqual([]);
        await stand();
        madeTaller(false);
        enter();
        await settle();
        expect(plugin.calls).toEqual([]);
        await stand();
        enter();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_suggestion", args: { id: "r1", add: true, nickname: "Rin" } }]);
    });
});
