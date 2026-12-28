// The Profile page with the dummy hooks, pressed as a person presses it: what it shows, and what it asks of its
// hooks. The dummy answers as the plugin's live queries do (hooks-dummy.ts): the page is only ever HANDED answers.
//
// Each test names what it holds; each was seen to fail from a fault planted in page.ts (listed in the commit that
// added it, and in .caches/plants_profiles_ui.py).
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { type DummyOptions, NOW, THIS_NODE, makeDummy } from "./hooks-dummy";
import { mount, providerOf, tidyAddress, whatChanged } from "./page";

const MARKUP = fs.readFileSync(path.resolve(__dirname, "../index.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body>") + 6, MARKUP.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");

/** A page: its own piece of the document, so that two can be open at once. */
const page = (dummy: ReturnType<typeof makeDummy>) => {
    const root = document.createElement("div");
    root.innerHTML = BODY;
    document.body.append(root);
    const mounted = mount(root, dummy.hooks);
    const at = <T extends HTMLElement = HTMLElement>(testid: string) => root.querySelector<T>(`[data-testid="${testid}"]`)!;
    const all = (testid: string) => [...root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`)];
    return {
        root,
        stop: mounted.stop,
        at,
        all,
        words: (testid: string) => at(testid).textContent,
        who: () => root.querySelector("#who")!.textContent,
        type: (testid: string, text: string) => {
            const field = at<HTMLInputElement>(testid);
            if (field.disabled) throw new Error(`disabled: ${testid}`);
            field.value = text;
            field.dispatchEvent(new Event("input", { bubbles: true }));
        },
        press: (testid: string, nth = 0) => {
            const target = all(testid)[nth] as HTMLButtonElement | undefined;
            if (!target) throw new Error(`nothing to press: ${testid}`);
            if (target.disabled || target.hidden) throw new Error(`not to be pressed: ${testid}`);
            target.click();
        },
        value: (testid: string) => at<HTMLInputElement>(testid).value,
        can: (testid: string) => !at<HTMLButtonElement>(testid).disabled && !at(testid).hidden,
        picture: () => at("face").querySelector("img")?.getAttribute("src") ?? null,
    };
};
/** Lets what was asked for settle (promises), without any timer. */
const settled = async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
};
const ALICE = { displayName: "Alice", bio: "of the host", provider: THIS_NODE };
const open = (options: DummyOptions = {}) => {
    const dummy = makeDummy({ mine: ALICE, ...options });
    return { dummy, ...page(dummy) };
};

beforeEach(() => {
    document.body.innerHTML = "";
});

describe("what you say of yourself", () => {
    it("shows the profile it is handed: on the card and in the form", () => {
        const p = open();
        expect([p.words("shown-name"), p.words("shown-account"), p.words("shown-bio")]).toEqual(["Alice", "@alice", "of the host"]);
        expect([p.value("display-name"), p.value("bio")]).toEqual(["Alice", "of the host"]);
        expect(p.root.querySelector("#letter")?.textContent).toBe("A");
        expect(p.at("pending").hidden).toBe(true);
        // Nothing changed: nothing to save.
        expect(p.can("save")).toBe(false);
    });

    it("says that it is not updating by itself only while its answer says so, and what it shows stays", () => {
        const p = open();
        expect(p.at("not-followed").hidden).toBe(true);
        p.dummy.follow(false);
        expect([p.at("not-followed").hidden, p.words("not-followed")]).toEqual([false, "Not updating by itself right now. It refreshes when you open this page or make a change."]);
        expect([p.words("shown-name"), p.value("display-name")]).toEqual(["Alice", "Alice"]);
        // A change made elsewhere that reaches the page while it says so still shows.
        p.dummy.changedElsewhere({ displayName: "Alice of the terminal" });
        expect([p.words("shown-name"), p.at("not-followed").hidden]).toEqual(["Alice of the terminal", false]);
        p.dummy.follow(true);
        expect([p.at("not-followed").hidden, p.words("shown-name")]).toEqual([true, "Alice of the terminal"]);
        // Nobody signed in: nothing is shown, and nothing is said of it.
        p.dummy.follow(false);
        p.dummy.signIn("");
        expect(p.at("not-followed").hidden).toBe(true);
    });

    it("an account that has said nothing is shown by its name", () => {
        const p = open({ mine: {} });
        expect([p.words("shown-name"), p.words("shown-account")]).toEqual(["@alice", ""]);
        expect(p.root.querySelector("#letter")?.textContent).toBe("A");
    });

    it("a save shows from the watched answer, first as being saved and then as saved, and one press is one call", async () => {
        const p = open();
        p.type("display-name", "Alice L.");
        p.press("save");
        // Not confirmed yet: the card has the new name, marked; nothing can be sent on top of it.
        expect([p.words("shown-name"), p.at("pending").hidden, p.words("pending")]).toEqual(["Alice L.", false, "Saving…"]);
        expect([p.can("save"), p.at<HTMLButtonElement>("choose-picture").disabled]).toEqual([false, true]);
        expect(p.words("save-status")).toBe("");
        p.dummy.confirm();
        await settled();
        expect([p.words("shown-name"), p.at("pending").hidden, p.words("save-status")]).toEqual(["Alice L.", true, "Saved"]);
        // Saved is saved: nothing left to save, and what was sent was sent once, with only what changed.
        expect(p.can("save")).toBe(false);
        expect(p.dummy.calls).toEqual([`save {"words":{"displayName":"Alice L.","bio":"of the host"},"provider":null}`]);
    });

    it("a second open page shows the change too, as it happens, having done nothing", async () => {
        const dummy = makeDummy({ mine: ALICE });
        const first = page(dummy);
        const second = page(dummy);
        first.type("bio", "of the page");
        first.press("save");
        expect([second.words("shown-bio"), second.at("pending").hidden]).toEqual(["of the page", false]);
        // (Its form is still what the network has: it did not type.)
        expect(second.value("bio")).toBe("of the host");
        dummy.confirm();
        await settled();
        expect([second.words("shown-bio"), second.at("pending").hidden, second.value("bio")]).toEqual(["of the page", true, "of the page"]);
        expect(second.can("save")).toBe(false);
        expect(second.words("save-status")).toBe("");
    });

    it("while a change made on another page is being saved, nothing is sent on top of it", async () => {
        const dummy = makeDummy({ mine: ALICE });
        const first = page(dummy);
        const second = page(dummy);
        first.type("display-name", "Alice L.");
        first.press("save");
        second.type("bio", "typed meanwhile");
        expect([second.can("save"), second.at<HTMLButtonElement>("choose-picture").disabled]).toEqual([false, true]);
        dummy.confirm();
        await settled();
        // Then it can, and what was typed meanwhile is still there.
        expect([second.can("save"), second.value("bio"), second.value("display-name")]).toEqual([true, "typed meanwhile", "Alice L."]);
    });

    it("a save the network refuses says why, the card is as it was, and the form stays as typed", async () => {
        const p = open();
        p.type("display-name", "Alice L.");
        p.press("save");
        p.dummy.refuse("too many today");
        await settled();
        expect([p.words("shown-name"), p.at("pending").hidden]).toEqual(["Alice", true]);
        expect([p.words("save-status"), p.at("save-status").className]).toEqual(["Not saved: too many today", "note bad"]);
        expect([p.value("display-name"), p.can("save")]).toEqual(["Alice L.", true]);
    });

    it("in a shared account the save is a proposal: said calmly, in the words it comes with", async () => {
        const p = open({ sendFails: () => "proposed: Proposed for acme — waiting for approval" });
        p.type("display-name", "Acme");
        p.press("save");
        await settled();
        expect([p.words("save-status"), p.at("save-status").className]).toEqual(["Proposed for acme — waiting for approval", "note"]);
        expect(p.value("display-name")).toBe("Acme");
    });

    it("what you are typing is yours: a change from elsewhere replaces only the fields you have not touched", () => {
        const p = open();
        p.type("display-name", "Alice typing");
        p.dummy.changedElsewhere({ displayName: "Alice elsewhere", bio: "from the phone" });
        expect([p.value("display-name"), p.value("bio")]).toEqual(["Alice typing", "from the phone"]);
        expect(p.words("shown-name")).toBe("Alice elsewhere");
        expect(p.can("save")).toBe(true);
    });

    it("the plugin started again for the same account: what you typed is still there, and can be saved", async () => {
        const p = open({ decisions: { permissions: [{ app: "chat", since: NOW }] } });
        p.type("display-name", "Alice typing");
        p.dummy.startedAgain();
        expect([p.who(), p.value("display-name"), p.value("bio"), p.words("shown-name")]).toEqual(["@alice", "Alice typing", "of the host", "Alice"]);
        expect(p.words("granted")).toContain("@chat");
        p.press("save");
        await settled();
        expect(p.dummy.calls).toEqual([`save ${JSON.stringify({ words: { displayName: "Alice typing", bio: "of the host" }, provider: null })}`]);
    });

    it("an answer that could not be read is said, and what was shown stays", () => {
        const p = open();
        p.dummy.failMine("It could not be read.");
        expect([p.words("save-status"), p.at("save-status").className]).toEqual(["It could not be read.", "note bad"]);
        expect(p.words("shown-name")).toBe("Alice");
    });

    it("nothing could be read (the plugin could not be started): the reason is said, ONE control asks again, and the answer then shows", () => {
        const dummy = makeDummy({ mine: ALICE });
        dummy.unreadable("It could not be started.");
        const p = page(dummy);
        expect([p.words("save-status"), p.at("save-status").className, p.words("granted")]).toEqual(["It could not be started.", "note bad", "It could not be started."]);
        expect(p.all("retry").length).toBe(1);
        expect(p.can("retry")).toBe(true);
        // Asked again while it still cannot be read: said again, the control stays.
        p.press("retry");
        expect([dummy.calls, p.words("save-status"), p.can("retry")]).toEqual([["retry"], "It could not be started.", true]);
        // It can be read now: nothing changes until the person asks.
        dummy.readable();
        expect(p.words("shown-name")).toBe("@alice");
        p.press("retry");
        expect([p.words("shown-name"), p.value("display-name"), p.words("save-status"), p.words("granted")]).toEqual(["Alice", "Alice", "", "No app reads profiles for you."]);
        expect(p.at("retry").hidden).toBe(true);
    });

    it("a profile that was never read: the fields can be typed in, NOTHING CAN BE SAVED over it, and what was typed stays when it is read", async () => {
        const dummy = makeDummy({ mine: ALICE });
        dummy.unreadable("It could not be started.");
        const p = page(dummy);
        p.type("display-name", "Alice typing");
        expect(p.can("save")).toBe(false);
        // (Also by the form's own submit, which a key press makes without the button.)
        p.root.querySelector("form")!.dispatchEvent(new Event("submit", { cancelable: true, bubbles: true }));
        await settled();
        expect(dummy.calls).toEqual([]);
        dummy.readable();
        p.press("retry");
        // What was typed is kept; what was not typed is as the network has it; and now it can be saved, as a change of the name only.
        expect([p.value("display-name"), p.value("bio"), p.can("save")]).toEqual(["Alice typing", "of the host", true]);
        p.press("save");
        await settled();
        expect(dummy.calls).toEqual(["retry", `save ${JSON.stringify({ words: { displayName: "Alice typing", bio: "of the host" }, provider: null })}`]);
    });

    it("one answer that could not be read after the profile was shown: the control asks again, and nobody signed in is offered none", () => {
        const p = open();
        expect(p.at("retry").hidden).toBe(true);
        p.dummy.failMine("It could not be read.");
        expect(p.can("retry")).toBe(true);
        p.press("retry");
        expect([p.at("retry").hidden, p.words("save-status")]).toEqual([true, ""]);
        p.dummy.failMine("It could not be read.");
        p.dummy.signIn("");
        expect(p.at("retry").hidden).toBe(true);
    });

    it("another account: nothing of the first is left, and the other's profile is shown", () => {
        const p = open({ decisions: { permissions: [{ app: "chat", since: NOW }] } });
        p.type("display-name", "Alice typing");
        p.dummy.signIn("bob", { displayName: "Bob" });
        expect([p.who(), p.words("shown-name"), p.value("display-name"), p.value("bio")]).toEqual(["@bob", "Bob", "Bob", ""]);
        expect(p.words("granted")).toBe("No app reads profiles for you.");
        p.dummy.signIn("");
        expect([p.who(), p.words("shown-name"), p.value("display-name")]).toEqual(["Not signed in", "", ""]);
        expect(p.at<HTMLInputElement>("display-name").disabled).toBe(true);
        expect(p.words("granted")).toBe("Sign in to see them.");
    });

    it("says what the session says about what is shown", () => {
        const p = open();
        expect(p.root.querySelector<HTMLElement>("#banner")!.hidden).toBe(true);
        p.dummy.notice("What is shown may be behind: the connection is being made again.");
        const banner = p.root.querySelector<HTMLElement>("#banner")!;
        expect([banner.hidden, banner.textContent]).toEqual([false, "What is shown may be behind: the connection is being made again."]);
    });

    it("a page that was closed is handed nothing more", () => {
        const p = open();
        expect(p.dummy.watching()).toBe(2);
        p.stop();
        expect(p.dummy.watching()).toBe(0);
    });
});

describe("your picture", () => {
    const PICTURE = { contentType: "image/jpeg", image: new Uint8Array([0, 255, 128, 7]) };

    it("a picture chosen is sent as its bytes, shown from them while it is being saved, and then from its address", async () => {
        const p = open({ pick: async () => PICTURE });
        expect([p.picture(), p.words("choose-picture"), p.at("remove-picture").hidden]).toEqual([null, "Add a picture", true]);
        p.press("choose-picture");
        await settled();
        expect(p.dummy.calls).toEqual(["setPicture image/jpeg 4"]);
        expect(p.picture()).toMatch(/^blob:/);
        expect(p.at("pending").hidden).toBe(false);
        p.dummy.confirm();
        await settled();
        expect([p.picture(), p.at("pending").hidden]).toEqual(["/avatar/alice?v=101", true]);
        expect([p.words("choose-picture"), p.can("remove-picture")]).toEqual(["Change picture", true]);
    });

    it("no picture chosen: nothing is sent", async () => {
        const p = open({ pick: async () => null });
        p.press("choose-picture");
        await settled();
        expect([p.dummy.calls, p.words("picture-status"), p.can("choose-picture")]).toEqual([[], "", true]);
    });

    it("a file that is no picture is said to be none, and nothing is sent", async () => {
        const p = open({ pick: () => Promise.reject(new Error("InvalidStateError")) });
        p.press("choose-picture");
        await settled();
        expect([p.dummy.calls, p.words("picture-status")]).toEqual([[], "Not saved: that file could not be read as a picture"]);
    });

    it("a picture is taken away in one press, and is gone as the watched answer says", async () => {
        const p = open({ mine: { ...ALICE, picture: "/avatar/alice", pictureBlock: 7 } });
        expect(p.picture()).toBe("/avatar/alice?v=7");
        p.press("remove-picture");
        expect([p.picture(), p.at("pending").hidden, p.at("remove-picture").hidden]).toEqual([null, false, true]);
        expect(p.root.querySelector("#letter")?.textContent).toBe("A");
        p.dummy.confirm();
        await settled();
        expect([p.dummy.calls, p.picture(), p.words("choose-picture")]).toEqual([["removePicture"], null, "Add a picture"]);
    });

    // The picture is a file of the person's own files: changed there, its address no longer serves it until the
    // person chooses a picture again. The page hears of that only as a picture that does not load.
    it("a picture that does not load is drawn as none is, can still be changed or taken away, and another is tried", async () => {
        const p = open({ mine: { ...ALICE, picture: "/avatar/alice", pictureBlock: 7 }, pick: async () => PICTURE });
        expect(p.picture()).toBe("/avatar/alice?v=7");
        p.at("face").querySelector("img")!.dispatchEvent(new Event("error"));
        expect([p.picture(), p.root.querySelector("#letter")?.textContent]).toEqual([null, "A"]);
        expect([p.words("choose-picture"), p.can("choose-picture"), p.can("remove-picture")]).toEqual(["Change picture", true, true]);
        p.press("choose-picture");
        await settled();
        p.dummy.confirm();
        await settled();
        expect(p.picture()).toBe("/avatar/alice?v=101");
    });

    // An account whose name does not fit an account number is written as the text of its number, `#` and thirteen
    // characters (gofractally/psibase#2718): where its picture is, is said with that text.
    it("the picture of a person whose name is hashed is shown from an address the node is asked for whole", () => {
        /** What a browser makes of the address: the path the node is asked for, what follows `?`, and what is never sent (from `#` on). */
        const asked = (src: string | null) => {
            const url = new URL(src ?? "", "https://profiles.example");
            return { path: decodeURIComponent(url.pathname), version: url.search, kept: url.hash };
        };
        const p = open({ user: "tkbznonku", mine: { ...ALICE, picture: "/avatar/#lahl5g6q6hxia", pictureBlock: 7 } });
        expect(asked(p.picture())).toEqual({ path: "/avatar/#lahl5g6q6hxia", version: "?v=7", kept: "" });
        // (A name that reads back: the address it had.)
        const other = open({ user: "tkaghnhqw", mine: { ...ALICE, picture: "/avatar/tkaghnhqw", pictureBlock: 7 } });
        expect(other.picture()).toBe("/avatar/tkaghnhqw?v=7");
    });

    it("the picture of a second open page changes with it", async () => {
        const dummy = makeDummy({ mine: ALICE, pick: async () => PICTURE });
        const first = page(dummy);
        const second = page(dummy);
        first.press("choose-picture");
        await settled();
        expect(second.picture()).toMatch(/^blob:/);
        dummy.confirm();
        await settled();
        expect(second.picture()).toBe("/avatar/alice?v=101");
    });
});

// THE CHAIN REFUSES FOR WANT OF RESOURCES (refused.ts): the page says so as a person would, and the chain's own
// sentence is under Details, never on the face of the page.
describe("a send the chain refuses for want of resources", () => {
    const PICTURE = { contentType: "image/jpeg", image: new Uint8Array([0, 255, 128, 7]) };
    const REFUSAL = "chain: alice has insufficient resource balance";
    const PLAIN = "Not saved: your account does not have enough resources for this picture yet.";
    const BEHIND = "The network said: alice has insufficient resource balance";
    /** Everything the page shows outside Details. */
    const face = (p: ReturnType<typeof open>) => {
        const copy = p.root.cloneNode(true) as HTMLElement;
        copy.querySelector("#details")!.remove();
        return copy.textContent ?? "";
    };
    const details = (p: ReturnType<typeof open>) => p.root.querySelector<HTMLDetailsElement>("#details")!;
    const refusedPicture = async (words: string) => {
        const p = open({ pick: async () => PICTURE });
        p.press("choose-picture");
        await settled();
        p.dummy.refuse(words);
        await settled();
        return p;
    };

    it("a picture: plain words by the button, the chain's own sentence under Details and nowhere on the face of the page", async () => {
        const p = await refusedPicture(REFUSAL);
        expect([p.words("picture-status"), p.at("picture-status").className]).toEqual([PLAIN, "note bad"]);
        expect(face(p)).not.toMatch(/chain:|insufficient|resource balance/);
        expect([details(p).open, details(p).contains(p.at("network-said")), p.at("network-said").hidden, p.words("network-said")]).toEqual([false, true, false, BEHIND]);
        // (Nothing was saved, and another can be chosen.)
        expect([p.picture(), p.words("choose-picture"), p.can("choose-picture")]).toEqual([null, "Add a picture", true]);
    });

    it("another refusal of the chain is said as it was, and nothing is put under Details", async () => {
        const p = await refusedPicture("chain: that file is not a picture");
        expect(p.words("picture-status")).toBe("Not saved: chain: that file is not a picture");
        expect([p.at("network-said").hidden, p.words("network-said")]).toEqual([true, ""]);
    });

    it("a Save: the same words, of a change; the sentence leaves Details when the line no longer says it", async () => {
        const p = open();
        p.type("display-name", "Alice L.");
        p.press("save");
        p.dummy.refuse(REFUSAL);
        await settled();
        expect(p.words("save-status")).toBe("Not saved: your account does not have enough resources for this change yet.");
        expect([p.at("network-said").hidden, p.words("network-said")]).toEqual([false, BEHIND]);
        p.press("save");
        expect([p.words("save-status"), p.at("network-said").hidden, p.words("network-said")]).toEqual(["", true, ""]);
        p.dummy.confirm();
        await settled();
        expect([p.words("save-status"), p.at("network-said").hidden]).toEqual(["Saved", true]);
    });

    it("the sentence stays under Details for as long as its line says the refusal: something else done does not take it away", async () => {
        const p = await refusedPicture(REFUSAL);
        p.type("display-name", "Alice L.");
        p.press("save");
        p.dummy.confirm();
        await settled();
        expect([p.words("save-status"), p.words("picture-status")]).toEqual(["Saved", PLAIN]);
        expect([p.at("network-said").hidden, p.words("network-said")]).toEqual([false, BEHIND]);
    });

    it("another account signs in: nothing of the refusal stays", async () => {
        const p = await refusedPicture(REFUSAL);
        p.dummy.signIn("bob");
        expect([p.words("picture-status"), p.at("network-said").hidden, p.words("network-said")]).toEqual(["", true, ""]);
    });
});

describe("where others reach you (Details)", () => {
    it("is under Details, and nowhere else on the page", () => {
        const p = open();
        const details = p.root.querySelector("details")!;
        expect(details.querySelector("summary")?.textContent).toBe("Details");
        expect(details.contains(p.at("provider"))).toBe(true);
        const outside = p.root.cloneNode(true) as HTMLElement;
        outside.querySelector("details")!.remove();
        expect(outside.textContent).not.toMatch(/provider|node\b|plugin|query|transaction|block/i);
    });

    it("an account that named none is offered this node, and its first save publishes it", async () => {
        const p = open({ mine: { displayName: "Alice" } });
        expect([p.value("provider"), p.words("provider-note")]).toEqual([THIS_NODE, "Not published yet. Save publishes this node as where others reach you."]);
        p.press("save");
        p.dummy.confirm();
        await settled();
        expect(p.dummy.calls).toEqual([`save {"words":null,"provider":"${THIS_NODE}"}`]);
        expect([p.words("provider-note"), p.can("save")]).toEqual(["This node. Others reach you here.", false]);
    });

    it("an address is put in the form of one as it is typed: nobody is asked to fix it", () => {
        const p = open();
        p.type("provider", " HTTPS://Node.Example ");
        expect(p.value("provider")).toBe("https://node.example");
        expect([p.words("provider-note"), p.at("provider-here").hidden, p.can("save")]).toEqual(["Not saved yet.", false, true]);
        p.press("provider-here");
        expect([p.value("provider"), p.at("provider-here").hidden, p.can("save")]).toEqual([THIS_NODE, true, false]);
    });

    it("the words of each state of it", () => {
        const p = open({ mine: { ...ALICE, provider: "https://other.example" } });
        expect(p.words("provider-note")).toBe("Another node than this one. Others reach you there.");
        p.type("provider", "");
        expect(p.words("provider-note")).toBe("Save takes your provider off your profile.");
        const q = open({ mine: { displayName: "A" } });
        q.type("provider", "");
        expect(q.words("provider-note")).toBe("None published.");
        q.type("provider", "https://x.example");
        expect(q.words("provider-note")).toBe("Not published yet.");
    });

    it("what one save sends: the words where they changed, the provider where it changed", () => {
        const was = { account: "a", displayName: "A", bio: "b", picture: "", pictureBlock: 0, unsavedPicture: null, provider: "https://x.example" };
        expect(whatChanged(was, { displayName: "A", bio: "b" }, "https://x.example")).toEqual({ words: null, provider: null });
        expect(whatChanged(was, { displayName: "A", bio: "c" }, "https://x.example")).toEqual({ words: { displayName: "A", bio: "c" }, provider: null });
        expect(whatChanged(was, { displayName: "A", bio: "b" }, "")).toEqual({ words: null, provider: "" });
        expect(providerOf(" https://x.example/ ")).toBe("https://x.example");
        expect(providerOf("https://x.example/path")).toBe("https://x.example/path");
        expect(tidyAddress(" HTTP://A.b :8080")).toBe("http://a.b:8080");
    });
});

describe("the apps that read profiles", () => {
    const decisions = {
        permissions: [
            { app: "chat", since: NOW },
            { app: "tokens", since: NOW },
        ],
        declined: [{ app: "forum", since: NOW }],
    };

    it("an app that asks is listed with its reason in its own words, and is answered where it is listed, in one press", async () => {
        const p = open();
        expect(p.root.querySelector<HTMLElement>("#waiting")!.hidden).toBe(true);
        const asked = p.dummy.appAsks("shop", "to show who you trade with");
        expect(p.root.querySelector<HTMLElement>("#waiting")!.hidden).toBe(false);
        expect(p.words("requests")).toContain("@shop asks to read profiles");
        expect(p.words("requests")).toContain("It says: “to show who you trade with”");
        expect(p.words("requests")).not.toContain("while you were in");
        p.press("request-allow");
        await settled();
        expect(p.dummy.calls).toEqual([`answerRequest ${asked.id} true`]);
        // Gone from the list, and among the allowed, because the watched answer says so.
        expect(p.root.querySelector<HTMLElement>("#waiting")!.hidden).toBe(true);
        expect(p.words("granted")).toContain("@shop");
    });

    it("an app that gives no reason has none shown, and one that asked from another app's page says where", () => {
        const p = open();
        p.dummy.appAsks("shop", "", "forum");
        expect(p.words("requests")).not.toContain("It says");
        expect(p.words("requests")).toContain("It asked while you were in @forum.");
    });

    it("a no is kept: the app is among those said no to, and not among the allowed", async () => {
        const p = open();
        const asked = p.dummy.appAsks("shop");
        p.press("request-decline");
        await settled();
        expect(p.dummy.calls).toEqual([`answerRequest ${asked.id} false`]);
        expect([p.words("declined"), p.words("granted")]).toEqual([expect.stringContaining("@shop"), "No app reads profiles for you."]);
        expect(p.root.querySelector<HTMLElement>("#refused")!.hidden).toBe(false);
    });

    it("an allowed app is stopped by its own button, and only it", async () => {
        const p = open({ decisions });
        expect(p.all("granted-stop").length).toBe(2);
        p.press("granted-stop", 1);
        await settled();
        expect(p.dummy.calls).toEqual(["revoke tokens"]);
        expect(p.words("granted")).toContain("@chat");
        expect(p.words("granted")).not.toContain("@tokens");
    });

    it("an app said no to can be allowed, or be let ask again", async () => {
        const p = open({ decisions });
        p.press("declined-again");
        await settled();
        expect(p.dummy.calls).toEqual(["askAgain forum"]);
        expect(p.root.querySelector<HTMLElement>("#refused")!.hidden).toBe(true);
        const q = open({ decisions });
        q.press("declined-allow");
        await settled();
        expect(q.dummy.calls).toEqual(["grant forum"]);
        expect(q.words("granted")).toContain("@forum");
    });

    it("an app's request shows on a second open page as it is made, and goes from it when answered on the first", async () => {
        const dummy = makeDummy({ mine: ALICE });
        const first = page(dummy);
        const second = page(dummy);
        dummy.appAsks("shop");
        expect(second.all("request-allow").length).toBe(1);
        first.press("request-allow");
        await settled();
        expect(second.all("request-allow").length).toBe(0);
        expect(second.words("granted")).toContain("@shop");
    });
});
