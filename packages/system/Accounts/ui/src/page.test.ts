// The Accounts page with the dummy hooks, pressed as a person presses it:
// what it shows in each state, and what it asks of its hooks.
//
// Each test names what it holds; each was seen to fail from a fault planted
// in page.ts or hooks-dummy.ts (listed in the commit that added it).
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Asking } from "./hooks";
import { type DummyFile, type DummyOptions, NOW, PROBLEM, type Sample, always, makeDummy, problemOf, question, sampleWorld } from "./hooks-dummy";
import { SPEC, markWords, specMarkdown, specOf } from "./spec-status";
import { buildView, mark, markAlways } from "./spec-view";
import { ELSEWHERE, NOT_A_PROGRAM, type Tab, cleanName, fingerprintWords, mount, sizeWords, teamProblem, timeLeft } from "./page";

// The live hooks, with the node's library answered here: who is signed in, and nothing else.
vi.mock("@psibase/common-lib", () => ({
    account: { links: { signIn: () => "https://x/sign-in" } },
    clientPlugin: () => ({
        state: () => ({ status: "live", user: "alice", reason: "" }),
        onState: () => () => {},
        onSession: () => () => {},
        onPresent: () => () => {},
        on: () => () => {},
        networkName: async () => ({ name: "psinet" }),
        call: async (method: string) => (method === "requests" || method === "trusted" ? { edges: [], pageInfo: { hasNextPage: false } } : null),
        callAs: async () => "",
    }),
}));

/** The smallest program (a core module with nothing in it), a text file, and a component's first bytes. */
const PROGRAM = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
const TEXT = new TextEncoder().encode("#!/bin/sh\necho hello\n");
const COMPONENT = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x0d, 0x00, 0x01, 0x00]);
/** SHA-256 of PROGRAM. */
const PROGRAM_HASH = "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476";

const at = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`)];
const words = (testid: string) => at(testid)?.textContent ?? null;
/** The buttons and links that are the primary action of what is shown. */
const primaries = () => [...document.querySelectorAll<HTMLElement>(".primary")].map((b) => b.dataset.testid);

/** The page at rest (on its Program tab unless another is named); the files the person picks, in order. */
const open = async (options: DummyOptions = {}, picks: (DummyFile | null)[] = [], tab: Tab = "program", account = "") => {
    const dummy = makeDummy({ pick: async () => picks.shift() ?? null, ...options });
    const page = mount(document.getElementById("page")!, dummy, tab, account);
    await page.idle();
    /** Presses the `nth` thing of that name, inside `within` where given. */
    const press = async (testid: string, nth = 0, within: ParentNode = document) => {
        const target = within.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`)[nth];
        if (!target) throw new Error(`nothing to press: ${testid}`);
        if ((target as HTMLButtonElement).disabled) throw new Error(`disabled: ${testid}`);
        target.click();
        await page.idle();
    };
    /** Types into the `nth` field of that name, as a keyboard does: the value, then the event. */
    const type = async (testid: string, text: string, nth = 0, within: ParentNode = document) => {
        const target = within.querySelectorAll<HTMLInputElement>(`[data-testid="${testid}"]`)[nth];
        if (!target) throw new Error(`nothing to type in: ${testid}`);
        target.value = text;
        target.dispatchEvent(new Event("input", { bubbles: true }));
        await page.idle();
        return target;
    };
    return { dummy, page, press, type };
};
/** The sample world with one account's record changed. */
const worldWith = (account: string, change: Partial<Sample>) => {
    const world = sampleWorld();
    world[account] = { ...world[account], ...change };
    return world;
};
/** The words on the page a person reads without opening Details. */
const outsideDetails = () => {
    const page = document.getElementById("page")!.cloneNode(true) as HTMLElement;
    page.querySelectorAll("details").forEach((details) => details.remove());
    return page.textContent ?? "";
};
const members = (which: "manager" | "owner") => [...at(`team-${which}`)!.querySelectorAll<HTMLElement>('[data-testid="member-row"]')].map((row) => row.dataset.member);
const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

beforeEach(() => {
    document.body.innerHTML = '<main id="page"></main>';
    window.history.replaceState(null, "", "#");
});

describe("the path and the tabs", () => {
    it("says network / Accounts / account, and the four tabs in order", async () => {
        await open({ network: "psinet", user: "alice" });
        expect(words("path")).toBe("psinet/Accounts/alice");
        expect([...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent)).toEqual(["Profile", "Security", "Authority", "Program"]);
        expect(at("tab-program")!.getAttribute("aria-selected")).toBe("true");
        expect(at("tab-profile")!.getAttribute("aria-selected")).toBe("false");
    });

    it("nobody signed in: one thing to do, and nothing of any account", async () => {
        const { dummy } = await open({ user: "", requests: [request("r1", "shop", "alice")] });
        expect(primaries()).toEqual(["sign-in"]);
        expect(at("sign-in")!.getAttribute("href")).toBe("#sign-in");
        expect(document.querySelector('[role="tab"]')).toBeNull();
        expect(at("request")).toBeNull();
        expect(words("path")).toBe("psinet/Accounts");
        // Nothing of any account was asked for.
        expect(dummy.reads).toEqual([]);
    });

    it("another account signs in: nothing of the one before is shown, not for a moment, and its own is read", async () => {
        const { dummy, page } = await open({ user: "alice", requests: [request("r1", "shop", "alice")], trusted: [{ account: "alice", app: "market", since: 1_779_000_000 }] });
        expect(at("request")).not.toBeNull();
        dummy.reads.length = 0;
        dummy.signIn("bob");
        // At once, before anything is read again: alice's request is not bob's to answer.
        expect(at("request")).toBeNull();
        expect(all("trusted-row")).toEqual([]);
        expect(words("path")).toBe("psinet/Accounts/bob");
        await page.idle();
        expect(dummy.reads.sort()).toEqual(["authority bob", "profile bob", "program bob", "requests", "security bob", "trusted"]);
    });
});

const request = (id: string, app: string, account: string): Asking => ({
    id,
    app,
    account,
    code_hash: "ab".repeat(32),
    size: 2048,
    question: question(app, account),
    always: always(app),
    asked_at: 1_780_000_000,
});

describe("the Program tab", () => {
    it("an account with no program says so, and offers the one action", async () => {
        await open({ user: "alice", program: { known: true, runs: false } });
        expect(words("program-status")).toBe("@alice runs no program.");
        expect(primaries()).toEqual(["program-replace"]);
        // It has none to replace: the action is to add one.
        expect(words("program-replace")).toBe("Add a program");
        expect(words("trusted-empty")).toBe("No app is trusted.");
    });

    it("an account with a program says so, with the day only where it is known", async () => {
        await open({ user: "alice", program: { known: true, runs: true } });
        expect(words("program-status")).toBe("@alice runs a program.");
        expect(words("program-replace")).toBe("Replace program");

        document.body.innerHTML = '<main id="page"></main>';
        const since = Date.UTC(2026, 3, 12, 12) / 1000;
        await open({ user: "alice", program: { known: true, runs: true, since } });
        expect(words("program-status")).toBe(`@alice runs a program, since ${new Date(since * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" })}.`);
    });

    it("says nothing of a program where that cannot be known", async () => {
        await open({ user: "alice", program: { known: false } });
        expect(at("program-status")).toBeNull();
        expect(primaries()).toEqual(["program-replace"]);
        expect(words("program-replace")).toBe("Replace program");
    });

    it("a file that is no program is refused in plain words, with the check's own inside Details, and cannot be sent", async () => {
        const { dummy, press } = await open({ user: "alice" }, [{ name: "notes.txt", bytes: TEXT }, { name: "part.wasm", bytes: COMPONENT }, { name: "empty.wasm", bytes: new Uint8Array() }]);
        await press("program-replace");
        expect(words("program-file")).toBe("notes.txt");
        // What a program is made of is not a person's to read: the check's own words are in Details.
        expect(words("program-problem")).toBe(NOT_A_PROGRAM);
        expect(outsideDetails()).not.toMatch(/webassembly|wasm|magic|header/i);
        expect(words("details")).toContain(PROBLEM.notProgram);
        // One action: another file. Nothing on the page sends this one.
        expect(primaries()).toEqual(["program-choose-again"]);
        expect(at("program-confirm-replace")).toBeNull();
        expect(words("details")).toContain(`${TEXT.length} bytes`);

        await press("program-choose-again");
        expect(words("program-problem")).toBe(NOT_A_PROGRAM);
        expect(outsideDetails()).not.toMatch(/webassembly|component|module/i);
        expect(words("details")).toContain(PROBLEM.component);
        await press("program-choose-again");
        // A refusal a person can act on is said as it is.
        expect(words("program-problem")).toBe(PROBLEM.empty);
        expect(words("details")).not.toContain("What the check said");
        // (An empty file was read: its fingerprint is of no bytes.)
        await press("program-cancel");
        expect(at("program-problem")).toBeNull();
        expect(primaries()).toEqual(["program-replace"]);
        expect(dummy.did).toEqual([]);
    });

    it("a program is shown before it is sent, sent only on the confirming press, and then the account runs it", async () => {
        const { dummy, press } = await open({ user: "alice", program: { known: true, runs: true }, now: () => 1_781_000_000 }, [{ name: "service.wasm", bytes: PROGRAM }]);
        await press("program-replace");
        // Chosen and checked: nothing sent yet.
        expect(dummy.did).toEqual([]);
        expect(words("program-confirm")).toBe("Replace the program of @alice with service.wasm?");
        expect(primaries()).toEqual(["program-confirm-replace"]);
        // The technical facts are in Details, closed, and nowhere else.
        const details = at("details") as HTMLDetailsElement;
        expect(details.open).toBe(false);
        expect(details.textContent).toContain("8 bytes");
        expect(details.textContent).toContain(fingerprintWords(PROGRAM_HASH));
        const outside = at("program")!.cloneNode(true) as HTMLElement;
        outside.querySelector("details")!.remove();
        expect(outside.textContent).not.toMatch(/fingerprint|sha|[0-9a-f]{4} [0-9a-f]{4}|bytes/i);

        await press("program-confirm-replace");
        expect(dummy.did).toEqual(["replace alice service.wasm"]);
        expect(words("program-notice")).toBe("The program was replaced.");
        expect(words("program-status")).toContain("@alice runs a program, since ");
        expect(primaries()).toEqual(["program-replace"]);
    });

    it("an account's first program is added, not replaced: the words say so at each step", async () => {
        const { dummy, press } = await open({ user: "alice", program: { known: true, runs: false } }, [{ name: "service.wasm", bytes: PROGRAM }]);
        await press("program-replace");
        expect(words("program-confirm")).toBe("Add service.wasm as the program of @alice?");
        expect(words("program-confirm-replace")).toBe("Add program");
        expect(words("program-checked")).toBe("The file was checked on this device and is a program.");
        await press("program-confirm-replace");
        expect(dummy.did).toEqual(["replace alice service.wasm"]);
        expect(words("program-notice")).toBe("The program was added.");
        // Now it has one, the action is to replace it.
        expect(words("program-replace")).toBe("Replace program");
    });

    it("cancelling before the confirming press sends nothing; choosing nothing changes nothing", async () => {
        const { dummy, press } = await open({ user: "alice" }, [{ name: "service.wasm", bytes: PROGRAM }, null]);
        await press("program-replace");
        await press("program-cancel");
        expect(dummy.did).toEqual([]);
        expect(words("program-status")).toBe("@alice runs no program.");
        expect(at("program-notice")).toBeNull();
        // The chooser closed with nothing chosen.
        await press("program-replace");
        expect(primaries()).toEqual(["program-replace"]);
        expect(at("program-confirm")).toBeNull();
    });

    it("a program that was not taken says why in the words that came back, and can be tried again", async () => {
        let fails: string | null = "alice has too little to pay for this.";
        const { dummy, press } = await open({ user: "alice", program: { known: true, runs: true }, sendFails: () => fails }, [{ name: "service.wasm", bytes: PROGRAM }]);
        await press("program-replace");
        await press("program-confirm-replace");
        expect(words("program-failed")).toBe("Not replaced: alice has too little to pay for this.");
        // Words a person can act on are said as they are, and once.
        expect(words("details")).not.toContain("What the network said");
        expect(primaries()).toEqual(["program-confirm-replace"]);
        expect(words("program-confirm-replace")).toBe("Try again");
        expect(at("program-notice")).toBeNull();

        fails = null;
        await press("program-confirm-replace");
        expect(dummy.did).toEqual(["replace alice service.wasm", "replace alice service.wasm"]);
        expect(words("program-notice")).toBe("The program was replaced.");
    });
});

describe("the Program tab, what the network says of a file it does not take", () => {
    const SAID = "native WASM must export called, a function (i64, i64, i64, i32, i32) -> ()";

    it("is said in a plain sentence, the network's own words inside Details, for a program replaced and for a first one", async () => {
        const { press } = await open({ user: "alice", program: { known: true, runs: true }, sendFails: () => SAID }, [{ name: "service.wasm", bytes: PROGRAM }]);
        await press("program-replace");
        await press("program-confirm-replace");
        expect(words("program-failed")).toBe("Not replaced: this file is not a program this network can run.");
        // (The file's own name is the person's: service.wasm.)
        expect(outsideDetails()).not.toMatch(/native|WASM|export|i64|i32|function/);
        const details = at("details") as HTMLDetailsElement;
        expect(details.open).toBe(false);
        expect([...details.querySelectorAll("dt")].map((name) => name.textContent)).toEqual(["File", "Size", "Fingerprint (SHA-256)", "What the network said"]);
        expect(details.querySelector("dd:last-of-type")!.textContent).toBe(SAID);
        expect(primaries()).toEqual(["program-confirm-replace"]);

        document.body.innerHTML = '<main id="page"></main>';
        const first = await open({ user: "alice", program: { known: true, runs: false }, sendFails: () => SAID }, [{ name: "service.wasm", bytes: PROGRAM }]);
        await first.press("program-replace");
        await first.press("program-confirm-replace");
        expect(words("program-failed")).toBe("Not added: this file is not a program this network can run.");
        expect(words("details")).toContain(SAID);
    });
});

describe("the Program tab, where the person cannot be asked for a file", () => {
    it("says where the program is replaced, in one sentence in the button's place, and offers nothing to press for it", async () => {
        const { dummy } = await open({ user: "alice", program: { known: true, runs: true }, chooser: false, trusted: [{ account: "alice", app: "appstore", since: NOW }] }, [{ name: "service.wasm", bytes: PROGRAM }]);
        // What is known of the program is still said.
        expect(words("program-status")).toBe("@alice runs a program.");
        expect(words("program-elsewhere")).toBe("Replacing the program is done from the terminal for now.");
        expect(words("program-elsewhere")).toBe(ELSEWHERE.replace);
        expect(at("program-replace")).toBeNull();
        expect(primaries()).toEqual([]);
        expect(at("program")!.querySelector("button")).toBeNull();
        // The rest of the tab is as it was.
        expect(all("trusted-row").length).toBe(1);
        expect(outsideDetails()).not.toMatch(/wasm|plugin|host|method|chooser/i);
        expect(dummy.did).toEqual([]);
    });

    it("an account that runs no program is told the same of adding one", async () => {
        await open({ user: "alice", program: { known: true, runs: false }, chooser: false });
        expect(words("program-status")).toBe("@alice runs no program.");
        expect(words("program-elsewhere")).toBe("Adding a program is done from the terminal for now.");
        expect(at("program-replace")).toBeNull();
    });

    it("where they can be asked, the button is there and the sentence is not", async () => {
        await open({ user: "alice", program: { known: true, runs: true } });
        expect(at("program-elsewhere")).toBeNull();
        expect(primaries()).toEqual(["program-replace"]);
    });

    it("is asked once, and not again for another account or another tab", async () => {
        const dummy = makeDummy({ user: "alice" });
        let asked = 0;
        const page = mount(document.getElementById("page")!, { ...dummy, chooserOffered: async () => (asked++, false) }, "program");
        await page.idle();
        at("tab-profile")!.click();
        await page.idle();
        at("tab-program")!.click();
        await page.idle();
        dummy.signIn("bob");
        await page.idle();
        // (bob, a sample, runs no program.)
        expect(words("program-elsewhere")).toBe(ELSEWHERE.add);
        expect(asked).toBe(1);
        page.stop();
    });

    it("no answer is no: the sentence, never a button that asks for nothing", async () => {
        const dummy = makeDummy({ user: "alice" });
        const page = mount(document.getElementById("page")!, { ...dummy, chooserOffered: () => Promise.reject(new Error("no such method: offered")) }, "program");
        await page.idle();
        expect(at("program-replace")).toBeNull();
        expect(words("program-elsewhere")).toBe(ELSEWHERE.add);
        expect(outsideDetails()).not.toMatch(/method/i);
        page.stop();
    });
});

describe("another app asks", () => {
    it("the question is the plugin's, exactly, and is the one thing on the page", async () => {
        await open({ user: "alice", requests: [request("r1", "shop", "alice")] });
        expect(words("request-question")).toBe("Allow shop to replace the program of alice?");
        expect(at("request-always")!.parentElement!.textContent).toBe("Always trust shop for this");
        expect((at("request-always") as HTMLInputElement).checked).toBe(false);
        expect(words("request-allow")).toBe("Allow");
        expect(words("request-decline")).toBe("Don't allow");
        expect(primaries()).toEqual(["request-allow"]);
        expect(document.querySelector('[role="tab"]')).toBeNull();
        expect(at("program")).toBeNull();
        expect(words("details")).toContain("2.0 KB (2048 bytes)");
        expect((at("details") as HTMLDetailsElement).open).toBe(false);
    });

    it("Allow, this once: the answer is once, the app is not trusted, and the tabs are back", async () => {
        const { dummy, press } = await open({ user: "alice", requests: [request("r1", "shop", "alice")] });
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 allow"]);
        expect(at("request")).toBeNull();
        expect(words("trusted-empty")).toBe("No app is trusted.");
        expect(at("tab-program")!.getAttribute("aria-selected")).toBe("true");
        // Asked again later, it is asked about again.
        expect(dummy.appAsks("shop", "alice")).not.toBe("");
    });

    it("Allow with the box ticked: the app is trusted from then on, listed, and not asked about again", async () => {
        const { dummy, press, page } = await open({ user: "alice", requests: [request("r1", "shop", "alice")] });
        at("request-always")!.click();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 allow always"]);
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["shop"]);
        expect(dummy.appAsks("shop", "alice")).toBe("");
        await page.idle();
        expect(at("request")).toBeNull();
    });

    it("Don't allow is a refusal even with the box ticked, and the box is clear for the next request", async () => {
        const { dummy, press } = await open({ user: "alice", requests: [request("r1", "shop", "alice"), request("r2", "market", "alice")] });
        expect(words("request-more")).toBe("1 more request waits after this one.");
        at("request-always")!.click();
        await press("request-decline");
        expect(dummy.did).toEqual(["answer r1 refuse"]);
        // The next one, with nothing carried over.
        expect(words("request-question")).toBe("Allow market to replace the program of alice?");
        expect((at("request-always") as HTMLInputElement).checked).toBe(false);
        expect(at("request-more")).toBeNull();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 refuse", "answer r2 allow"]);
        expect(words("trusted-empty")).toBe("No app is trusted.");
    });

    it("a request that comes while the page is open is shown; the one the client presents comes first", async () => {
        const { dummy, page } = await open({ user: "alice" });
        expect(at("request")).toBeNull();
        dummy.appAsks("shop", "alice");
        const second = dummy.appAsks("market", "alice");
        await page.idle();
        expect(words("request-question")).toBe("Allow shop to replace the program of alice?");
        dummy.present(second);
        await page.idle();
        expect(words("request-question")).toBe("Allow market to replace the program of alice?");
    });

    it("an answer that failed says why and leaves the question to be answered", async () => {
        const { dummy, press } = await open({ user: "alice", requests: [request("r1", "shop", "alice")] });
        const answerRequest = dummy.answerRequest;
        dummy.answerRequest = async () => {
            throw new Error("that request is not waiting any more");
        };
        await press("request-allow");
        expect(words("request-note")).toBe("that request is not waiting any more");
        expect((at("request-allow") as HTMLButtonElement).disabled).toBe(false);
        dummy.answerRequest = answerRequest;
        await press("request-allow");
        expect(at("request")).toBeNull();
    });
});

describe("the trusted apps", () => {
    it("are listed, and Remove takes that one back and no other", async () => {
        const trusted = [
            { account: "alice", app: "shop", since: 1_779_000_000 },
            { account: "alice", app: "market", since: 1_779_100_000 },
        ];
        const { dummy, page } = await open({ user: "alice", trusted });
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["shop", "market"]);
        expect(all("trusted-remove").map((b) => b.getAttribute("aria-label"))).toEqual(["Remove shop from the trusted apps", "Remove market from the trusted apps"]);
        // No row's button is the page's primary action.
        expect(primaries()).toEqual(["program-replace"]);

        all("trusted-remove")[1].click();
        await page.idle();
        expect(dummy.did).toEqual(["distrust alice market"]);
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["shop"]);
        // It is asked about again; the other is still trusted.
        expect(dummy.appAsks("market", "alice")).not.toBe("");
        expect(dummy.appAsks("shop", "alice")).toBe("");
    });
});

describe("the Profile tab", () => {
    it("says who the account is: picture or initial, name, words, when and by whom, what kind, and why you may act as it", async () => {
        await open({}, [], "profile");
        expect(words("profile-initial")).toBe("A");
        expect(words("profile-display-name")).toBe("Alice Liddell");
        expect(words("profile-name")).toBe("@alice");
        expect(words("profile-bio")).toBe("Curiouser and curiouser.");
        expect(words("profile-created")).toBe(`Created ${day(sampleWorld().alice.created)}.`);
        expect(words("profile-invited")).toBe("Invited by @bob.");
        expect(words("profile-kind")).toBe("A person's account.");
        expect(words("profile-access")).toBe("You can act as this account because you are signed in as it.");
        // Nothing here is the page's primary action, and nothing leads out of the page.
        expect(primaries()).toEqual([]);
        expect(document.querySelector("#page a")).toBeNull();
    });

    it("an account that runs a program says so in one line that opens its Program tab; a team's member is told that is why", async () => {
        const { press } = await open({}, [], "profile", "acme");
        expect(words("path")).toBe("psinet/Accounts/acme");
        expect(words("profile-display-name")).toBe("Acme Inc.");
        expect(words("profile-created")).toBe(`Created ${day(sampleWorld().acme.created)} by @alice.`);
        expect(at("profile-invited")).toBeNull();
        expect(words("profile-kind")).toContain("This account runs a program");
        expect(words("profile-access")).toBe("You can act as this account because you are a member of the team that controls it.");
        await press("profile-to-program");
        expect(at("tab-program")!.getAttribute("aria-selected")).toBe("true");
        expect(words("program-status")).toContain("@acme runs a program, since ");
    });

    it("an account its creator still holds says: you own and manage it", async () => {
        await open({}, [], "profile", "teaparty");
        expect(words("profile-access")).toBe("You can act as this account because you own and manage it.");
        // No name and no words yet: the one action offers to add them.
        expect(at("profile-display-name")).toBeNull();
        expect(words("about-edit")).toBe("Add a name and a few words");
    });

    it("the name and the words are edited in place: sent on Save only, as typed, and shown", async () => {
        const { dummy, press, type } = await open({}, [], "profile");
        await press("about-edit");
        expect((at("about-name") as HTMLInputElement).value).toBe("Alice Liddell");
        expect(primaries()).toEqual(["about-save"]);
        await type("about-name", "  Alice L. ");
        await type("about-bio", "Down the rabbit hole.");
        expect(dummy.did).toEqual([]);
        await press("about-save");
        expect(dummy.did).toEqual(['about alice ["Alice L.","Down the rabbit hole."]']);
        expect(words("profile-display-name")).toBe("Alice L.");
        expect(words("profile-bio")).toBe("Down the rabbit hole.");
        expect(at("about-name")).toBeNull();

        // Cancel sends nothing and shows what was there.
        await press("about-edit");
        await type("about-name", "Somebody else");
        await press("about-cancel");
        expect(dummy.did.length).toBe(1);
        expect(words("profile-display-name")).toBe("Alice L.");
    });

    it("a save that failed says why and keeps what was typed, to be sent again", async () => {
        let fails: string | null = "the network is not answering";
        const { dummy, press, type } = await open({ fails: () => fails }, [], "profile");
        await press("about-edit");
        await type("about-name", "Alice the Great");
        await press("about-save");
        expect(words("profile-note")).toBe("Not saved: the network is not answering");
        expect((at("about-name") as HTMLInputElement).value).toBe("Alice the Great");
        fails = null;
        await press("about-save");
        expect(dummy.did.length).toBe(2);
        expect(words("profile-display-name")).toBe("Alice the Great");
        expect(at("profile-note")).toBeNull();
    });

    it("lists the accounts this one owns or manages, each with how; pressing one shows that account, and Back returns", async () => {
        const { dummy, press } = await open({}, [], "profile");
        expect(all("related-row").map((row) => [row.dataset.account, row.querySelector("small")!.textContent])).toEqual([
            ["acme", "On the team that controls it"],
            ["teaparty", "Owns and manages it"],
        ]);
        expect(at("viewing")).toBeNull();
        dummy.reads.length = 0;
        await press("related-row", 1);
        expect(words("path")).toBe("psinet/Accounts/teaparty");
        expect(words("profile-name")).toBe("@teaparty");
        expect(window.location.hash).toBe("#teaparty/profile");
        expect(dummy.reads).toContain("profile teaparty");
        expect(dummy.reads).toContain("authority teaparty");
        expect(words("related-empty")).toBe("None.");
        expect(words("viewing")).toContain("You are signed in as @alice.");
        await press("back");
        expect(words("path")).toBe("psinet/Accounts/alice");
        expect(window.location.hash).toBe("#profile");
    });
});

describe("going from one account to another", () => {
    it("an answer about an account that is no longer shown is dropped, however late it comes", async () => {
        const dummy = makeDummy();
        const profile = dummy.profile;
        let late: () => void = () => {};
        // acme's answer is held back until the person is back on their own account.
        dummy.profile = async (account) => {
            if (account === "acme") await new Promise<void>((resolve) => void (late = resolve));
            return profile(account);
        };
        const page = mount(document.getElementById("page")!, dummy, "profile", "acme");
        page.show("", "profile");
        late();
        await page.idle();
        expect(words("profile-name")).toBe("@alice");
        expect(words("profile-display-name")).toBe("Alice Liddell");
        expect(words("profile-access")).toBe("You can act as this account because you are signed in as it.");
    });

    it("what was staged or typed for one account is not carried to the next", async () => {
        const { page, press } = await open({}, [], "authority", "acme");
        await press("member-remove", 1, at("team-owner")!);
        expect(members("owner")).toEqual(["alice", "erin"]);
        page.show("teaparty", "authority");
        await page.idle();
        expect(members("owner")).toEqual(["alice"]);
        expect(words("authority-problem")).toBe("Nothing to save.");
        page.show("acme", "authority");
        await page.idle();
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);
    });
});

describe("the Security tab", () => {
    it("lists the passkeys with the day each was added and marks this device; Add a passkey is the one primary action", async () => {
        const { dummy, press } = await open({}, [], "security");
        const { passkeys } = sampleWorld().alice;
        expect(all("passkey-row").map((row) => row.textContent)).toEqual([`iPhoneAdded ${day(passkeys[0].added)}`, `MacBook Air This deviceAdded ${day(passkeys[1].added)}`]);
        expect(all("passkey-this").length).toBe(1);
        expect(primaries()).toEqual(["passkey-add"]);
        await press("passkey-add");
        expect(dummy.did).toEqual(["add-passkey alice"]);
        expect(all("passkey-row").length).toBe(3);
        expect(words("security-note")).toBe("The passkey was added.");
        expect(all("activity-row")[0].textContent).toContain("A passkey was added: Passkey 3");
    });

    it("key types are cards with the current one marked; Apply comes with a different pick, sends that one, and the mark moves", async () => {
        const { dummy, press } = await open({}, [], "security");
        expect(all("key-type").map((card) => card.dataset.id)).toEqual(["standard", "p384", "quantum"]);
        const marked = () => all("key-type").filter((card) => card.querySelector('[data-testid="key-type-current"]')).map((card) => card.dataset.id);
        const checked = () => all("key-type-pick").map((radio) => (radio as HTMLInputElement).checked);
        expect(marked()).toEqual(["standard"]);
        expect(checked()).toEqual([true, false, false]);
        // Nothing to apply until another is picked.
        expect(at("key-type-apply")).toBeNull();

        await press("key-type-pick", 2);
        expect(checked()).toEqual([false, false, true]);
        expect(marked()).toEqual(["standard"]);
        // Apply is now the one primary action of the tab.
        expect(primaries()).toEqual(["key-type-apply"]);
        expect(dummy.did).toEqual([]);
        // Picking the current one again: nothing to apply.
        await press("key-type-pick", 0);
        expect(at("key-type-apply")).toBeNull();
        expect(primaries()).toEqual(["passkey-add"]);

        await press("key-type-pick", 1);
        await press("key-type-apply");
        expect(dummy.did).toEqual(["key-type alice p384"]);
        expect(marked()).toEqual(["p384"]);
        expect(at("key-type-apply")).toBeNull();
        expect(words("security-note")).toBe("The key type was changed.");
    });

    it("a key type that was not applied says why, and the pick is kept to apply again", async () => {
        let fails: string | null = "the passkey was not given";
        const { dummy, press } = await open({ fails: () => fails }, [], "security");
        await press("key-type-pick", 2);
        await press("key-type-apply");
        expect(words("security-note")).toBe("Not changed: the passkey was not given");
        expect((all("key-type-pick")[2] as HTMLInputElement).checked).toBe(true);
        expect(at("key-type")!.querySelector('[data-testid="key-type-current"]')).not.toBeNull();
        fails = null;
        await press("key-type-apply");
        expect(dummy.did).toEqual(["key-type alice quantum", "key-type alice quantum"]);
        expect(all("key-type")[2].querySelector('[data-testid="key-type-current"]')).not.toBeNull();
    });

    it("no recovery partner: says what that means; one is set with a name put right as it is typed, and a waiting time", async () => {
        const { dummy, press, type } = await open({ world: worldWith("alice", { recovery: { partner: "", waitDays: 7 } }) }, [], "security");
        expect(words("recovery-none")).toBe("No recovery partner. If you lose every passkey, nobody can get this account back.");
        expect(at("recovery-change")).toBeNull();
        await press("recovery-set");
        const input = await type("recovery-partner-input", " @Bob ");
        // The person is never asked to fix it: it is fixed.
        expect(input.value).toBe("bob");
        const wait = at("recovery-wait") as HTMLSelectElement;
        expect(wait.value).toBe("7");
        wait.value = "14";
        wait.dispatchEvent(new Event("change", { bubbles: true }));
        expect(dummy.did).toEqual([]);
        await press("recovery-save");
        expect(dummy.did).toEqual(["recovery alice bob 14"]);
        expect(words("recovery-set-words")).toBe("@bob can get this account back for you after a waiting time of 14 days. You can cancel a recovery during that time.");
        expect(at("recovery-partner-input")).toBeNull();
    });

    it("a recovery partner that is set is shown with its waiting time, and can be changed or removed", async () => {
        const { dummy, press } = await open({}, [], "security");
        expect(words("recovery-set-words")).toContain("@bob can get this account back for you after a waiting time of 7 days.");
        expect(at("recovery-running")).toBeNull();
        await press("recovery-change");
        expect((at("recovery-partner-input") as HTMLInputElement).value).toBe("bob");
        await press("recovery-form-cancel");
        await press("recovery-remove");
        expect(dummy.did).toEqual(["recovery alice - 7"]);
        expect(at("recovery-none")).not.toBeNull();
        expect(words("security-note")).toBe("The recovery partner was removed.");
    });

    it("a recovery under way says who started it and how long is left; cancelling it is the one primary action, and ends it", async () => {
        const { dummy, press } = await open({}, [], "security", "liddell");
        const { inProgress } = sampleWorld().liddell.recovery;
        expect(words("recovery-running-words")).toBe(`@bob started it on ${day(inProgress!.started)}. Unless you cancel it, @bob takes control of @liddell in 2 days 4 hours.`);
        expect(primaries()).toEqual(["recovery-cancel"]);
        // The partner is not changed under a recovery.
        expect(at("recovery-change")).toBeNull();
        await press("recovery-cancel");
        expect(dummy.did).toEqual(["cancel-recovery liddell"]);
        expect(at("recovery-running")).toBeNull();
        expect(words("security-note")).toBe("The recovery was cancelled.");
        expect(words("recovery-set-words")).toContain("@bob can get this account back");
        expect(primaries()).toEqual(["passkey-add"]);
    });

    it("an account nobody signs in to directly says so plainly, shows none of the sign-in things, and points to Authority", async () => {
        const { press } = await open({}, [], "security", "acme");
        expect(words("security-indirect")).toBe("Nobody signs in to @acme directly. People act as it through its teams, each signing in to their own account.");
        for (const absent of ["passkeys", "key-types", "recovery", "activity", "passkey-add"]) expect(at(absent)).toBeNull();
        expect(primaries()).toEqual([]);
        await press("security-to-authority");
        expect(at("tab-authority")!.getAttribute("aria-selected")).toBe("true");
        expect(at("team-owner")).not.toBeNull();
    });

    it("the recent activity is the last five, newest first, each with its day", async () => {
        const activity = [1, 2, 3, 4, 5, 6, 7].map((n) => ({ at: NOW - n * 86_400, what: `Signed in, ${n}` }));
        await open({ world: worldWith("alice", { activity }) }, [], "security");
        expect(all("activity-row").map((row) => row.textContent)).toEqual([1, 2, 3, 4, 5].map((n) => `Signed in, ${n}${day(NOW - n * 86_400)}`));

        document.body.innerHTML = '<main id="page"></main>';
        await open({ world: worldWith("alice", { activity: [] }) }, [], "security");
        expect(words("activity-empty")).toBe("Nothing yet.");
    });
});

describe("the Authority tab", () => {
    it("shows the two teams, their members and the approvals each needs, and what waits with who has approved", async () => {
        await open({}, [], "authority", "acme");
        expect([...document.querySelectorAll("#page section h2")].map((h) => h.textContent)).toEqual(["Waiting for approval", "Day to day", "Control"]);
        expect(members("manager")).toEqual(["carol"]);
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);
        expect(all("needed-number").map((n) => n.textContent)).toEqual(["1", "2"]);
        expect(all("needed-of").map((n) => n.textContent)).toEqual(["of 1", "of 3"]);
        expect(all("pending-row").map((row) => row.querySelector("div")!.textContent)).toEqual([`Add @frank to Day to day` + `Asked by @dave on ${day(NOW - 86_400)}. Approved by @dave: 1 of 2 needed.`]);
        // One primary action, and nothing to send yet.
        expect(primaries()).toEqual(["authority-save-button"]);
        expect((at("authority-save-button") as HTMLButtonElement).disabled).toBe(true);
        expect(words("authority-problem")).toBe("Nothing to save.");
        expect(at("authority-discard")!.hidden).toBe(true);
    });

    it("a key is a member too, and is told from a person", async () => {
        await open({}, [], "authority");
        expect(at("team-manager")!.querySelector('[data-testid="member-row"]')!.textContent).toContain("Alice's passkey Key");
        expect(at("team-manager")!.querySelector(".account-name")).toBeNull();
    });

    it("a person is added by a name put right as it is typed; one that is no account, or a member already, is refused in words", async () => {
        const { dummy, press, type } = await open({}, [], "authority", "teaparty");
        const team = at("team-manager")!;
        const input = await type("member-name", "Frank ", 0, team);
        expect(input.value).toBe("frank");
        // Typing draws nothing again: the field is the same one, and keeps the person's place.
        expect(at("member-name")).toBe(input);
        await press("member-add", 0, at("team-manager")!);
        expect(members("manager")).toEqual(["alice", "frank"]);
        expect((at("member-name") as HTMLInputElement).value).toBe("");

        await type("member-name", "nobody1", 0, at("team-manager")!);
        await press("member-add", 0, at("team-manager")!);
        expect(words("team-note")).toBe("No account is named @nobody1.");
        expect(members("manager")).toEqual(["alice", "frank"]);
        await type("member-name", "FRANK", 0, at("team-manager")!);
        await press("member-add", 0, at("team-manager")!);
        expect(words("team-note")).toBe("@frank is already a member.");
        expect(members("manager")).toEqual(["alice", "frank"]);
        // The other team was not touched, and nothing was sent.
        expect(members("owner")).toEqual(["alice"]);
        expect(dummy.did).toEqual([]);

        await press("member-add-key", 0, at("team-owner")!);
        expect(members("owner")).toEqual(["alice", "This device's key 1"]);
    });

    it("a member is removed, never the last one, and never leaving more approvals needed than the members left can give", async () => {
        const { press } = await open({}, [], "authority", "acme");
        // Day to day has one member: it cannot be removed.
        expect((at("team-manager")!.querySelector('[data-testid="member-remove"]') as HTMLButtonElement).disabled).toBe(true);
        const owner = () => at("team-owner")!;
        await press("needed-more", 0, owner());
        expect(owner().querySelector('[data-testid="needed-number"]')!.textContent).toBe("3");
        await press("member-remove", 2, owner());
        expect(members("owner")).toEqual(["alice", "dave"]);
        expect(owner().querySelector('[data-testid="needed-number"]')!.textContent).toBe("2");
        expect(owner().querySelector('[data-testid="needed-of"]')!.textContent).toBe("of 2");
        await press("member-remove", 0, owner());
        expect(members("owner")).toEqual(["dave"]);
        expect(owner().querySelector('[data-testid="needed-number"]')!.textContent).toBe("1");
        expect((owner().querySelector('[data-testid="member-remove"]') as HTMLButtonElement).disabled).toBe(true);
    });

    it("the approvals stepper stops at 1 and at the number of members", async () => {
        const { press } = await open({}, [], "authority", "acme");
        const stepper = (which: "manager" | "owner") => {
            const team = at(`team-${which}`)!;
            const get = (testid: string) => team.querySelector<HTMLButtonElement>(`[data-testid="${testid}"]`)!;
            return { less: get("needed-less").disabled, number: get("needed-number").textContent, more: get("needed-more").disabled };
        };
        // One member: neither way.
        expect(stepper("manager")).toEqual({ less: true, number: "1", more: true });
        expect(stepper("owner")).toEqual({ less: false, number: "2", more: false });
        await press("needed-more", 0, at("team-owner")!);
        expect(stepper("owner")).toEqual({ less: false, number: "3", more: true });
        await press("needed-less", 0, at("team-owner")!);
        await press("needed-less", 0, at("team-owner")!);
        expect(stepper("owner")).toEqual({ less: true, number: "1", more: false });
    });

    it("Advanced gives each member a weight and the team a weight needed; what cannot work is said and cannot be saved", async () => {
        const { dummy, page, press, type } = await open({}, [], "authority", "acme");
        const owner = () => at("team-owner")!;
        expect(at("member-weight")).toBeNull();
        await press("team-advanced", 0, owner());
        expect(owner().querySelectorAll('[data-testid="member-weight"]').length).toBe(3);
        expect(at("team-manager")!.querySelector('[data-testid="member-weight"]')).toBeNull();
        expect(owner().querySelector('[data-testid="needed-less"]')).toBeNull();
        const save = () => at("authority-save-button") as HTMLButtonElement;

        // Only digits stay in a weight, whatever is typed.
        const weight = await type("member-weight", "2x", 0, owner());
        expect(weight.value).toBe("2");
        expect(words("team-total")).toBe("of 4 in all");
        expect(save().disabled).toBe(false);

        await type("team-threshold", "5", 0, owner());
        expect(words("authority-problem")).toBe("Control: 5 is needed, but all members together give only 4.");
        expect(save().disabled).toBe(true);
        await type("member-weight", "", 1, owner());
        expect(words("authority-problem")).toBe("Control: each weight is a whole number, 1 or more.");
        expect(save().disabled).toBe(true);
        await type("member-weight", "0", 1, owner());
        expect(save().disabled).toBe(true);
        await type("team-threshold", "", 0, owner());
        await type("member-weight", "1", 1, owner());
        expect(words("authority-problem")).toBe("Control: at least 1 approval is needed.");
        // Nothing is sent while it cannot work, even were the button pressed.
        save().disabled = false;
        save().click();
        await page.idle();
        expect(dummy.did).toEqual([]);

        await type("team-threshold", "3", 0, owner());
        expect(save().disabled).toBe(false);
        expect(words("authority-problem")).toContain("You have changes that are not saved.");
        await press("authority-save-button");
        expect(dummy.did).toEqual(["authority acme manager=carol:1/1 owner=alice:2,dave:1,erin:1/3"]);
    });

    it("leaving Advanced counts every member once again, with no more approvals needed than there are members", async () => {
        const { press, type } = await open({}, [], "authority", "acme");
        const owner = () => at("team-owner")!;
        await press("team-advanced", 0, owner());
        await type("member-weight", "5", 0, owner());
        await type("team-threshold", "6", 0, owner());
        expect(words("team-advanced")).toBe("Advanced: give members different weights");
        expect(owner().querySelector('[data-testid="team-advanced"]')!.textContent).toBe("Count every member once");
        await press("team-advanced", 0, owner());
        expect(owner().querySelector('[data-testid="member-weight"]')).toBeNull();
        expect(owner().querySelector('[data-testid="needed-number"]')!.textContent).toBe("3");
        expect(words("authority-problem")).toContain("You have changes that are not saved.");
    });

    it("a team that has weights opens in Advanced, and says them", async () => {
        const world = worldWith("teaparty", { owner: { members: [{ kind: "person", name: "alice", weight: 3 }, { kind: "person", name: "bob", weight: 1 }], threshold: 3 } });
        await open({ world }, [], "authority", "teaparty");
        expect([...at("team-owner")!.querySelectorAll<HTMLInputElement>('[data-testid="member-weight"]')].map((input) => input.value)).toEqual(["3", "1"]);
        expect((at("team-threshold") as HTMLInputElement).value).toBe("3");
        expect(words("team-total")).toBe("of 4 in all");
    });

    it("edits are staged: nothing is sent until Save changes, which sends both teams once; then there is nothing to save", async () => {
        const { dummy, press, type } = await open({}, [], "authority", "teaparty");
        await type("member-name", "bob", 0, at("team-manager")!);
        await press("member-add", 0, at("team-manager")!);
        await press("needed-more", 0, at("team-manager")!);
        expect(dummy.did).toEqual([]);
        expect(words("authority-problem")).toBe("You have changes that are not saved. Your passkey is asked for when you save.");
        expect(at("authority-discard")!.hidden).toBe(false);
        // A hand-over is not begun over unsaved changes.
        expect((at("hand-manager") as HTMLButtonElement).disabled).toBe(true);
        expect(primaries()).toEqual(["authority-save-button"]);

        await press("authority-save-button");
        expect(dummy.did).toEqual(["authority teaparty manager=alice:1,bob:1/2 owner=alice:1/1"]);
        expect(words("authority-note")).toBe("The changes were saved.");
        expect(members("manager")).toEqual(["alice", "bob"]);
        expect(words("authority-problem")).toBe("Nothing to save.");
        expect((at("authority-save-button") as HTMLButtonElement).disabled).toBe(true);
        expect((at("hand-manager") as HTMLButtonElement).disabled).toBe(false);
    });

    it("Discard puts back what was read, and sends nothing", async () => {
        const { dummy, press } = await open({}, [], "authority", "acme");
        await press("member-remove", 1, at("team-owner")!);
        await press("team-advanced", 0, at("team-manager")!);
        expect(members("owner")).toEqual(["alice", "erin"]);
        await press("authority-discard");
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);
        expect(at("member-weight")).toBeNull();
        expect(words("authority-problem")).toBe("Nothing to save.");
        expect(dummy.did).toEqual([]);
    });

    it("changes that others must approve are said to be sent and waiting, and are listed with your approval", async () => {
        const { dummy, press, type } = await open({}, [], "authority", "acme");
        await type("member-name", "frank", 0, at("team-owner")!);
        await press("member-add", 0, at("team-owner")!);
        await press("authority-save-button");
        expect(dummy.did).toEqual(["authority acme manager=carol:1/1 owner=alice:1,dave:1,erin:1,frank:1/2"]);
        expect(words("authority-note")).toBe("Sent. The changes wait for the others who control @acme to approve.");
        // Not done: the team is as it was, and the change is among those that wait.
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);
        expect(all("pending-row").map((row) => row.querySelector(".what")!.textContent)).toEqual(["Add @frank to Day to day", "Add @frank to Control"]);
        expect(all("pending-row")[1].textContent).toContain("Approved by @alice: 1 of 2 needed.");
    });

    it("a save that failed says why and keeps what was staged, to be sent again", async () => {
        let fails: string | null = "the passkey was not given";
        const { dummy, press, type } = await open({ fails: () => fails }, [], "authority", "teaparty");
        await type("member-name", "bob", 0, at("team-owner")!);
        await press("member-add", 0, at("team-owner")!);
        await press("authority-save-button");
        expect(words("authority-note")).toBe("Not saved: the passkey was not given");
        expect(members("owner")).toEqual(["alice", "bob"]);
        expect((at("authority-save-button") as HTMLButtonElement).disabled).toBe(false);
        fails = null;
        await press("authority-save-button");
        expect(dummy.did).toEqual(["authority teaparty manager=alice:1/1 owner=alice:1,bob:1/1", "authority teaparty manager=alice:1/1 owner=alice:1,bob:1/1"]);
        expect(words("authority-note")).toBe("The changes were saved.");
    });

    it("Change who manages: a name, then a confirming step that says what follows; sent on the confirming press only", async () => {
        const { dummy, press, type } = await open({}, [], "authority", "teaparty");
        await press("hand-manager");
        // The flow is the one thing on the tab.
        expect(at("team-manager")).toBeNull();
        expect(at("authority-save")).toBeNull();
        expect(words("flow-title")).toBe("Change who manages @teaparty");
        expect(primaries()).toEqual(["flow-continue"]);
        const name = await type("flow-name", "Nobody1");
        expect(name.value).toBe("nobody1");
        await press("flow-continue");
        expect(words("flow-note")).toBe("No account is named @nobody1.");
        expect(at("flow-confirm")).toBeNull();

        await type("flow-name", "BOB");
        await press("flow-continue");
        expect(words("flow-title")).toBe("Make @bob the manager of @teaparty?");
        expect(words("flow-consequence")).toBe("@bob will be able to do the day-to-day things as @teaparty. @alice will no longer be able to. Who controls @teaparty does not change.");
        expect(primaries()).toEqual(["flow-confirm"]);
        expect(words("flow-confirm")).toBe("Change manager");
        expect(dummy.did).toEqual([]);

        await press("flow-confirm");
        expect(dummy.did).toEqual(["hand-over teaparty manager bob"]);
        expect(at("flow")).toBeNull();
        expect(words("authority-note")).toBe("@bob now manages @teaparty.");
        expect(members("manager")).toEqual(["bob"]);
        expect(members("owner")).toEqual(["alice"]);
    });

    it("Hand over control says it cannot be taken back; Cancel sends nothing; where others must approve it waits", async () => {
        const { dummy, press, type } = await open({}, [], "authority", "acme");
        await press("hand-owner");
        expect(words("flow-title")).toBe("Hand over control of @acme");
        await type("flow-name", "frank");
        await press("flow-continue");
        expect(words("flow-title")).toBe("Hand over @acme to @frank?");
        expect(words("flow-consequence")).toBe("@frank will control @acme: who manages it, who controls it and how it is recovered. @alice, @dave, @erin will no longer control it and cannot take it back.");
        expect(words("flow-confirm")).toBe("Hand over control");
        await press("flow-cancel");
        expect(at("flow")).toBeNull();
        expect(dummy.did).toEqual([]);
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);

        await press("hand-owner");
        await type("flow-name", "frank");
        await press("flow-continue");
        await press("flow-confirm");
        expect(dummy.did).toEqual(["hand-over acme owner frank"]);
        expect(words("authority-note")).toBe("Sent. It waits for the others who control @acme to approve.");
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);
        expect(all("pending-row")[1].querySelector(".what")!.textContent).toBe("Hand over control to @frank");
    });

    it("a hand-over that failed says why on the confirming step, and can be tried again", async () => {
        let fails: string | null = "the passkey was not given";
        const { dummy, press, type } = await open({ fails: () => fails }, [], "authority", "teaparty");
        await press("hand-owner");
        await type("flow-name", "bob");
        await press("flow-continue");
        await press("flow-confirm");
        expect(words("flow-note")).toBe("Not changed: the passkey was not given");
        expect(words("flow-confirm")).toBe("Try again");
        expect(primaries()).toEqual(["flow-confirm"]);
        fails = null;
        await press("flow-confirm");
        expect(dummy.did).toEqual(["hand-over teaparty owner bob", "hand-over teaparty owner bob"]);
        expect(words("authority-note")).toBe("@bob now controls @teaparty.");
    });

    it("a change that waits is approved here by one who has not yet; with enough approvals it is done", async () => {
        const { dummy, press } = await open({}, [], "authority", "acme");
        expect(all("pending-approve").map((b) => b.getAttribute("aria-label"))).toEqual(["Approve: Add @frank to Day to day"]);
        await press("pending-approve");
        expect(dummy.did).toEqual(["approve acme change-1"]);
        expect(at("pending")).toBeNull();
        expect(members("manager")).toEqual(["carol", "frank"]);
        expect(words("authority-note")).toBe("You approved it.");
    });

    it("one who approved already is not offered Approve again; one who may not act sees the teams and can change nothing", async () => {
        await open({ user: "dave" }, [], "authority", "acme");
        expect(all("pending-row").length).toBe(1);
        expect(at("pending-approve")).toBeNull();
        expect(at("member-remove")).not.toBeNull();

        document.body.innerHTML = '<main id="page"></main>';
        await open({ user: "zed" }, [], "authority", "acme");
        expect(members("owner")).toEqual(["alice", "dave", "erin"]);
        expect(all("team-needed").map((p) => p.textContent)).toEqual(["Approvals needed: 1 of 1.", "Approvals needed: 2 of 3."]);
        for (const absent of ["member-remove", "member-add", "member-name", "needed-more", "team-advanced", "hand-owner", "authority-save", "pending-approve"]) expect(at(absent)).toBeNull();
        expect(primaries()).toEqual([]);
    });
});

describe("the live page", () => {
    it("shows only what the accounts plugin can say today: the account and its program; no Security, no Authority, nothing empty or promised", async () => {
        const { hooks: live } = await import("./hooks-live");
        window.history.replaceState(null, "", "#security");
        const page = mount(document.getElementById("page")!, live, "security");
        await page.idle();
        expect([...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent)).toEqual(["Profile", "Program"]);
        // The address named a tab that is not there: the first one is shown.
        expect(at("tab-profile")!.getAttribute("aria-selected")).toBe("true");
        expect(words("profile-name")).toBe("@alice");
        expect(words("profile-access")).toBe("You can act as this account because you are signed in as it.");
        for (const absent of ["profile-display-name", "profile-bio", "about-edit", "profile-created", "profile-invited", "profile-kind", "related", "security", "passkeys", "key-types", "recovery", "activity", "team-manager", "team-owner", "pending", "authority-save"])
            expect(at(absent)).toBeNull();
        expect(document.querySelector("#page a")).toBeNull();
        expect(document.querySelector("#page button:disabled")).toBeNull();
        expect(outsideDetails()).not.toMatch(/soon|to come|not yet|today/i);
        at("tab-program")!.click();
        await page.idle();
        // A page is not given the file chooser: the sentence, and nothing to press for it.
        expect(words("program-elsewhere")).toBe("Replacing the program is done from the terminal for now.");
        expect(at("program-replace")).toBeNull();
        expect(primaries()).toEqual([]);
        expect(document.querySelector("#page button:disabled")).toBeNull();
        expect(words("trusted-empty")).toBe("No app is trusted.");
        page.stop();
    });
});

describe("every screen", () => {
    const SCREENS = (["alice", "acme", "liddell", "teaparty"] as const).flatMap((account) => (["profile", "security", "authority", "program"] as const).map((tab) => [account, tab] as const));

    it("has at most one primary action, and no word of what things are made of outside Details", async () => {
        for (const [account, tab] of SCREENS) {
            document.body.innerHTML = '<main id="page"></main>';
            const { press } = await open({}, [], tab, account);
            expect(at(`tab-${tab}`)!.getAttribute("aria-selected"), `${account} ${tab}`).toBe("true");
            expect(primaries().length, `${account} ${tab}`).toBeLessThanOrEqual(1);
            expect(outsideDetails(), `${account} ${tab}`).not.toMatch(/wasm|webassembly|plugin|hash|transaction|service|auth-sig|auth-multi|pssz|threshold|multi-?sig|sha-?256/i);
            if (tab === "authority") {
                // In Advanced too.
                await press("team-advanced", 0, at("team-owner")!);
                expect(primaries().length, `${account} advanced`).toBe(1);
                expect(outsideDetails(), `${account} advanced`).not.toMatch(/threshold|service|transaction/i);
            }
        }
    });

    it("leads nowhere outside the page: no tab is a link to another app", async () => {
        for (const [account, tab] of SCREENS) {
            document.body.innerHTML = '<main id="page"></main>';
            await open({}, [], tab, account);
            expect(document.querySelector("#page a"), `${account} ${tab}`).toBeNull();
            expect(outsideDetails(), `${account} ${tab}`).not.toMatch(/\bOpen (Account|Shared account)\b|More to come|coming soon/i);
        }
    });
});

describe("the build status (the mock's, for the builder)", () => {
    const HOOKS_EXTRA = ["did", "reads", "appAsks", "present", "signIn"];
    /** Every item the page names, over every screen and state the mock can show. */
    const drawn = async () => {
        const ids = new Set<string>();
        const collect = () => document.querySelectorAll<HTMLElement>("[data-spec]").forEach((item) => ids.add(item.dataset.spec!));
        const fresh = () => void (document.body.innerHTML = '<main id="page"></main>');
        for (const account of ["alice", "acme", "liddell", "teaparty"])
            for (const tab of ["profile", "security", "authority", "program"] as const) {
                fresh();
                const { press } = await open({}, [], tab, account);
                collect();
                if (tab === "security" && account === "alice") {
                    await press("key-type-pick", 1);
                    collect();
                    await press("recovery-change");
                    collect();
                }
                if (tab === "authority" && account !== "alice") {
                    await press("hand-owner");
                    collect();
                }
            }
        fresh();
        const { press } = await open({ world: worldWith("alice", { recovery: { partner: "", waitDays: 7 } }) }, [], "security");
        collect();
        await press("recovery-set");
        collect();
        fresh();
        await open({ requests: [request("r1", "appstore", "alice")] });
        collect();
        return [...ids].sort();
    };

    it("every hook of the contract has a row in the table, and no row names a hook there is not", async () => {
        const { hooks: live } = await import("./hooks-live");
        const contract = Object.keys(live).sort();
        // The dummy answers the same contract, and nothing the table should know of besides.
        expect(Object.keys(makeDummy()).filter((name) => !HOOKS_EXTRA.includes(name)).sort()).toEqual(contract);
        const named = [...new Set(SPEC.flatMap((row) => row.hooks as string[]))].sort();
        expect(contract.filter((hook) => !named.includes(hook))).toEqual([]);
        expect(named.filter((hook) => !contract.includes(hook))).toEqual([]);
    });

    it("every item the page draws has a row, and every row is an item the mock draws: nothing is pruned from either", async () => {
        expect(await drawn()).toEqual(SPEC.map((row) => row.id).sort());
        expect(new Set(SPEC.map((row) => row.id)).size).toBe(SPEC.length);
    });

    it("a row says what it needs: nothing for what works today, the app for a plugin call, what is lacking for the chain; each with evidence", () => {
        for (const row of SPEC) {
            expect(row.evidence.length, row.id).toBeGreaterThan(0);
            expect(!!row.where, row.id).toBe(row.class !== "a");
            expect(!!row.needs, row.id).toBe(row.class !== "a");
        }
        expect([markWords(specOf("program.trusted")!), markWords(specOf("program.replace")!), markWords(specOf("profile.about")!), markWords(specOf("profile.created")!)]).toEqual([
            "works today",
            "works in the terminal today; in the browser needs host support: a file chooser for an app's page",
            "needs a call in accounts (asking profiles)",
            "needs chain support: created date and creator of an account",
        ]);
    });

    it("Build status puts one marker on every item, once, and off the page is as it was", async () => {
        const { press } = await open({}, [], "security");
        const page = document.getElementById("page")!;
        const before = page.textContent;
        expect(document.querySelector("[data-spec-mark]")).toBeNull();
        const stop = markAlways(page);
        const marks = () => [...page.querySelectorAll<HTMLElement>("[data-spec-mark]")].map((made) => made.dataset.specMark).sort();
        const items = () => [...page.querySelectorAll<HTMLElement>("[data-spec]")].map((item) => item.dataset.spec).sort();
        expect(marks()).toEqual(items());
        mark(page);
        expect(marks()).toEqual(items());
        expect(page.querySelector('[data-spec-mark="security.passkeys"]')!.textContent).toBe("needs chain support: a list of an account's passkeys with the day each was added");
        expect(page.querySelector('[data-spec-mark="security.keytype"]')!.textContent).toBe("needs a call in accounts (asking auth-sig)");
        // A control keeps its own words: its marker is beside it, not in it.
        expect(words("passkey-add")).toBe("Add a passkey");
        // The page draws again: the new items are marked too.
        await press("tab-program");
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(marks()).toEqual(items());
        expect(page.querySelector('[data-spec-mark="program.replace"]')!.textContent).toBe("works in the terminal today; in the browser needs host support: a file chooser for an app's page");
        expect(page.querySelector('[data-spec-mark="program.trusted"]')!.textContent).toBe("works today");
        await press("tab-security");
        stop();
        expect(document.querySelector("[data-spec-mark]")).toBeNull();
        expect(page.textContent).toBe(before);
    });

    it("What to build lists every row once, the chain's first, then the plugin calls, then the host's, then what works, each naming the item it unblocks", () => {
        const view = buildView(document);
        const groups = [...view.querySelectorAll<HTMLElement>('[data-testid="build-group"]')];
        const kinds = groups.map((group) => group.dataset.kind);
        expect([...new Set(kinds)]).toEqual(["Chain service change", "Plugin call", "Host support (works in the terminal today)", "Page only (works today)"]);
        const rows = [...view.querySelectorAll<HTMLElement>('[data-testid="build-row"]')];
        expect(rows.map((row) => row.dataset.id).sort()).toEqual(SPEC.map((row) => row.id).sort());
        for (const group of groups)
            for (const row of group.querySelectorAll<HTMLElement>('[data-testid="build-row"]')) {
                const spec = specOf(row.dataset.id!)!;
                expect({ a: "Page only (works today)", b: "Plugin call", c: "Chain service change", h: "Host support (works in the terminal today)" }[spec.class], spec.id).toBe(group.dataset.kind);
                expect(row.querySelector(".build-item")!.textContent).toBe(`${spec.screen}: ${spec.item}`);
            }
        // One thing to build may unblock several items: they are together.
        const slots = groups.find((group) => group.querySelector("h3")!.textContent === "Owner and manager of an account")!;
        expect([...slots.querySelectorAll<HTMLElement>('[data-testid="build-row"]')].map((row) => row.dataset.id)).toContain("authority.handover.owner");
        expect(slots.querySelectorAll('[data-testid="build-row"]').length).toBeGreaterThan(3);
    });

    it("SPEC.md is the table, written out: the two do not differ", () => {
        expect(fs.readFileSync(path.resolve(__dirname, "../SPEC.md"), "utf8")).toBe(specMarkdown());
        // The item is in the table with its status as it is: in the terminal it works, in a browser it waits for the host.
        expect(specMarkdown()).toContain("| Program | Choose a file, see it checked, confirm, replace the program (`program.replace`) | h: works in the terminal today; in the browser needs host support: a file chooser for an app's page |");
        expect(specMarkdown()).toContain("| Program | Trusted apps, each with Remove (`program.trusted`) | a: works today |");
    });

    it("the live page draws only items that work today", async () => {
        const { hooks: live } = await import("./hooks-live");
        const page = mount(document.getElementById("page")!, live, "profile");
        await page.idle();
        const classes = () => [...document.querySelectorAll<HTMLElement>("[data-spec]")].map((item) => [item.dataset.spec, specOf(item.dataset.spec!)?.class]);
        expect(classes().length).toBeGreaterThan(1);
        expect(classes().filter(([, status]) => status !== "a")).toEqual([]);
        at("tab-program")!.click();
        await page.idle();
        // Replacing the program waits for the host on a page: the item is not drawn, and what is drawn works.
        expect(classes().map(([id]) => id)).toEqual(["page.session", "program.trusted"]);
        expect(classes().filter(([, status]) => status !== "a")).toEqual([]);
        page.stop();
    });
});

describe("the words", () => {
    it("sizes and fingerprints are written for a person", () => {
        expect([sizeWords(1), sizeWords(512), sizeWords(48_211), sizeWords(2_516_582)]).toEqual(["1 byte", "512 bytes", "47.1 KB", "2.4 MB"]);
        expect(fingerprintWords("93a44bbb96c7")).toBe("93a4 4bbb 96c7");
    });

    it("a name is put right as it is typed; a time left is said in days and hours", () => {
        expect([cleanName("Alice"), cleanName(" @Bob_Smith "), cleanName("d.a.v.e!"), cleanName("42-Acme 7"), cleanName("a".repeat(30))]).toEqual(["alice", "bob-smith", "dave", "acme7", "a".repeat(18)]);
        expect([timeLeft(2 * 86_400 + 4 * 3600 + 5), timeLeft(86_400), timeLeft(5 * 3600 + 59), timeLeft(3600), timeLeft(12 * 60), timeLeft(59)]).toEqual(["2 days 4 hours", "1 day", "5 hours", "1 hour", "12 minutes", "less than a minute"]);
    });

    it("a team that cannot work is said to be so, in words", () => {
        const team = (weights: number[], threshold: number) => ({ members: weights.map((weight, n) => ({ kind: "person" as const, name: `m${n}`, weight })), threshold });
        expect(teamProblem("Control", team([1, 1], 2))).toBe("");
        expect(teamProblem("Control", team([], 1))).toBe("Control needs at least one member.");
        expect(teamProblem("Control", team([1, 1], 3))).toBe("Control: 3 is needed, but all members together give only 2.");
        expect(teamProblem("Control", team([1, 0], 1))).toBe("Control: each weight is a whole number, 1 or more.");
        expect(teamProblem("Control", team([1, 1], 0))).toBe("Control: at least 1 approval is needed.");
    });

    it("the dummy's check tells a program from what is none", () => {
        expect(problemOf(PROGRAM)).toBe("");
        expect(problemOf(TEXT)).toBe(PROBLEM.notProgram);
        expect(problemOf(PROGRAM.slice(0, 6))).toBe(PROBLEM.notProgram);
        expect(problemOf(COMPONENT)).toBe(PROBLEM.component);
        expect(problemOf(new Uint8Array())).toBe(PROBLEM.empty);
    });

    it("the dummy says what the plugin says: its question, its box and its refusals are the plugin's own text", () => {
        const plugin = fs.readFileSync(path.resolve(__dirname, "../../client-plugin/src/lib.rs"), "utf8");
        const api = fs.readFileSync(path.resolve(__dirname, "../../client-plugin/api/src/lib.rs"), "utf8");
        // The fixed words of each, as the Rust source has them (its `{}` are the numbers and names).
        expect(api).toContain('format!("Allow {app} to replace the program of {account}?")');
        expect(question("{app}", "{account}")).toBe("Allow {app} to replace the program of {account}?");
        expect(api).toContain('format!("Always trust {app} for this")');
        expect(always("{app}")).toBe("Always trust {app} for this");
        expect(plugin).toContain(`"${PROBLEM.empty}"`);
        expect(plugin).toContain(`"${PROBLEM.component}"`);
        expect(plugin).toContain(`"${PROBLEM.changed}"`);
        expect(plugin).toContain('"This file is not a WebAssembly program ({})."');
        expect(PROBLEM.notProgram).toMatch(/^This file is not a WebAssembly program \(.+\)\.$/);
        expect(plugin).toContain('"The program is too large: it is {} bytes, and a program is at most {} bytes."');
        expect(PROBLEM.large(9_000_000)).toBe("The program is too large: it is 9000000 bytes, and a program is at most 8388608 bytes.");
        expect(api).toContain("pub const MAX_CODE: usize = 8 * 1024 * 1024;");
    });
});
