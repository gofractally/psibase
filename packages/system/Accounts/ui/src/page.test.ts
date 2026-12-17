// The Accounts page with the dummy hooks, pressed as a person presses it:
// what it shows in each state, and what it asks of its hooks.
//
// Each test names what it holds; each was seen to fail from a fault planted
// in page.ts or hooks-dummy.ts (listed in the commit that added it).
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import type { AccountsHooks, Asking } from "./hooks";
import { type DummyFile, type DummyOptions, PROBLEM, always, makeDummy, problemOf, question } from "./hooks-dummy";
import { fingerprintWords, mount, sizeWords } from "./page";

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

/** The page on its Program tab, at rest; the files the person picks, in order. */
const open = async (options: DummyOptions = {}, picks: (DummyFile | null)[] = []) => {
    const dummy = makeDummy({ pick: async () => picks.shift() ?? null, ...options });
    const page = mount(document.getElementById("page")!, dummy, "program");
    await page.idle();
    const press = async (testid: string) => {
        const target = at(testid);
        if (!target) throw new Error(`nothing to press: ${testid}`);
        if ((target as HTMLButtonElement).disabled) throw new Error(`disabled: ${testid}`);
        target.click();
        await page.idle();
    };
    return { dummy, page, press };
};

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

    it("Profile is the name and a promise; Security and Authority each link to the app that manages them today", async () => {
        const links: AccountsHooks["links"] = { signIn: () => "https://x/sign-in", security: () => "https://auth-sig.x/", authority: () => "https://auth-multi.x/" };
        const { press } = await open({ user: "alice", links });
        await press("tab-profile");
        expect(words("profile-name")).toBe("@alice");
        expect(words("profile")).toContain("More to come.");
        expect(at("program")).toBeNull();
        expect(window.location.hash).toBe("#profile");

        await press("tab-security");
        expect(at("security-link")!.getAttribute("href")).toBe("https://auth-sig.x/");
        expect(words("security-link")).toBe("Open Account");
        await press("tab-authority");
        expect(at("authority-link")!.getAttribute("href")).toBe("https://auth-multi.x/");
        expect(words("authority-link")).toBe("Open Shared account");
        expect(primaries()).toEqual(["authority-link"]);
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
        expect(dummy.reads.sort()).toEqual(["program bob", "requests", "trusted"]);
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
        expect(words("program-replace")).toBe("Replace program");
        expect(words("trusted-empty")).toBe("No app is trusted.");
    });

    it("an account with a program says so, with the day only where it is known", async () => {
        await open({ user: "alice", program: { known: true, runs: true } });
        expect(words("program-status")).toBe("@alice runs a program.");

        document.body.innerHTML = '<main id="page"></main>';
        const since = Date.UTC(2026, 3, 12, 12) / 1000;
        await open({ user: "alice", program: { known: true, runs: true, since } });
        expect(words("program-status")).toBe(`@alice runs a program, since ${new Date(since * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" })}.`);
    });

    it("says nothing of a program where that cannot be known", async () => {
        await open({ user: "alice", program: { known: false } });
        expect(at("program-status")).toBeNull();
        expect(primaries()).toEqual(["program-replace"]);
    });

    it("a file that is no program is refused in the check's own words, and cannot be sent", async () => {
        const { dummy, press } = await open({ user: "alice" }, [{ name: "notes.txt", bytes: TEXT }, { name: "part.wasm", bytes: COMPONENT }, { name: "empty.wasm", bytes: new Uint8Array() }]);
        await press("program-replace");
        expect(words("program-file")).toBe("notes.txt");
        expect(words("program-problem")).toBe(PROBLEM.notProgram);
        // One action: another file. Nothing on the page sends this one.
        expect(primaries()).toEqual(["program-choose-again"]);
        expect(at("program-confirm-replace")).toBeNull();
        expect(words("details")).toContain(`${TEXT.length} bytes`);

        await press("program-choose-again");
        expect(words("program-problem")).toBe(PROBLEM.component);
        await press("program-choose-again");
        expect(words("program-problem")).toBe(PROBLEM.empty);
        // (An empty file was read: its fingerprint is of no bytes.)
        await press("program-cancel");
        expect(at("program-problem")).toBeNull();
        expect(primaries()).toEqual(["program-replace"]);
        expect(dummy.did).toEqual([]);
    });

    it("a program is shown before it is sent, sent only on the confirming press, and then the account runs it", async () => {
        const { dummy, press } = await open({ user: "alice", program: { known: true, runs: false }, now: () => 1_781_000_000 }, [{ name: "service.wasm", bytes: PROGRAM }]);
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
        const { dummy, press } = await open({ user: "alice", sendFails: () => fails }, [{ name: "service.wasm", bytes: PROGRAM }]);
        await press("program-replace");
        await press("program-confirm-replace");
        expect(words("program-failed")).toBe("Not replaced: alice has too little to pay for this.");
        expect(words("program-status") ?? "").not.toContain("runs a program");
        expect(primaries()).toEqual(["program-confirm-replace"]);
        expect(words("program-confirm-replace")).toBe("Try again");
        expect(at("program-notice")).toBeNull();

        fails = null;
        await press("program-confirm-replace");
        expect(dummy.did).toEqual(["replace alice service.wasm", "replace alice service.wasm"]);
        expect(words("program-notice")).toBe("The program was replaced.");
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

describe("the words", () => {
    it("sizes and fingerprints are written for a person", () => {
        expect([sizeWords(1), sizeWords(512), sizeWords(48_211), sizeWords(2_516_582)]).toEqual(["1 byte", "512 bytes", "47.1 KB", "2.4 MB"]);
        expect(fingerprintWords("93a44bbb96c7")).toBe("93a4 4bbb 96c7");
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
