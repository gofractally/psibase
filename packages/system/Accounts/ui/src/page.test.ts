// The Accounts page with the dummy hooks, pressed as a person presses it:
// what it shows in each state, and what it asks of its hooks.
//
// Each test names what it holds; each was seen to fail from a fault planted
// in page.ts or hooks-dummy.ts (listed in the commit that added it).
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Asking, AskingPages } from "./hooks";
import { AUTH_SERVICES, type DummyOptions, always, makeDummy, noPagesNote, noPagesQuestion, pagesAlways, pagesNote, pagesQuestion, question, sampleWorld } from "./hooks-dummy";
import { SPEC, citeWords, markWords, specMarkdown, specOf, under } from "./spec-status";
import { buildView, mark, markAlways } from "./spec-view";
import { placeAddress, placeEvent, placeNamed, placeOfPath } from "./place";
import { KEY_FORMATS, PANEL_SCRIPT, QUANTUM_TAG, panelBody } from "./panels-mock";
import { ELSEWHERE, PANEL_ALLOW, PANEL_HEIGHT, PANEL_SANDBOX, type Tab, cleanName, fingerprintWords, mount, panelHeight, sizeWords } from "./page";

// The live hooks, with the node's library answered here: who is signed in, and nothing else.
vi.mock("@psibase/common-lib", () => ({
    account: { links: { signIn: () => "https://x/sign-in" } },
    // (The page in Home: the test says whether it is framed there, and hears what it asks of Home.)
    onlyInHome: () => inHome.leaving,
    dock: {
        get framed() {
            return inHome.framed;
        },
        round: (want: string) => void inHome.asked.push(`round ${want}`),
        onRoute: (handler: (path: string) => void) => void (inHome.route = handler),
    },
    clientPlugin: () => ({
        state: () => ({ status: "live", user: "alice1", reason: "" }),
        onState: (handler: (state: unknown) => void) => {
            handler({ status: "live", user: "alice1", reason: "" });
            return () => {};
        },
        onSession: () => () => {},
        onPresent: () => () => {},
        networkName: async () => ({ name: "psinet" }),
        // (The plugin's live queries, as the node's library hands them on: the test answers them, with the bytes the plugin answers.)
        live: (query: Uint8Array, onItem: (item: unknown) => void) => {
            const one = { query, onItem, stopped: false };
            inHome.opened.push(one);
            return () => void (one.stopped = true);
        },
        call: async (method: string, args: unknown) => void inHome.called.push(`${method} ${JSON.stringify(args)}`),
    }),
}));

/** What the node's library says of Home, and what the live hooks asked of it (hoisted: the mock above reads it). */
const inHome = vi.hoisted(() => ({
    leaving: false,
    framed: false,
    asked: [] as string[],
    route: undefined as ((path: string) => void) | undefined,
    /** The live queries the live hooks opened, and the calls they made. */
    opened: [] as { query: Uint8Array; onItem: (item: unknown) => void; stopped: boolean }[],
    called: [] as string[],
}));
const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
/** The open live query whose request is that fixture's bytes. */
const liveQuery = (name: string) => {
    const bytes = Buffer.from(fixture(`${name}.request`));
    const found = inHome.opened.filter((one) => !one.stopped && bytes.equals(Buffer.from(one.query)));
    if (found.length !== 1) throw new Error(`${found.length} open live queries of ${name}`);
    return found[0];
};

const at = (testid: string, within: ParentNode = document) => within.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, within: ParentNode = document) => [...within.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`)];
const words = (testid: string, within: ParentNode = document) => at(testid, within)?.textContent ?? null;
/** The buttons and links that are the primary action of what is shown. */
const primaries = () => [...document.querySelectorAll<HTMLElement>(".primary")].map((b) => b.dataset.testid);

/** The page at rest (on its Services tab unless another is named). */
const open = async (options: DummyOptions = {}, tab: Tab = "services", account = "") => {
    const dummy = makeDummy(options);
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
    /** Picks who or what a slot is to be given to: a service's account, or "@" for another account. */
    const pick = async (value: string) => {
        const radio = document.querySelector<HTMLInputElement>(`[data-pick="${value}"] [data-testid="flow-pick"]`);
        if (!radio) throw new Error(`nothing to pick: ${value}`);
        radio.checked = true;
        radio.dispatchEvent(new Event("change", { bubbles: true }));
        await page.idle();
    };
    /** Opens the Owner card and the Manager card, whichever is closed. */
    const both = async () => {
        for (const slot of ["owner", "manager"]) if (at(`slot-toggle-${slot}`)?.getAttribute("aria-expanded") === "false") await press(`slot-toggle-${slot}`);
    };
    return { dummy, page, press, type, pick, both };
};
/** The words on the page a person reads without opening Details. */
const outsideDetails = () => {
    const page = document.getElementById("page")!.cloneNode(true) as HTMLElement;
    page.querySelectorAll("details").forEach((details) => details.remove());
    return page.textContent ?? "";
};
const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
const owner = () => at("slot-owner")!;
const manager = () => at("slot-manager")!;
/** A message as a frame's window posts it. (The test's document loads no frame: the frame is given a window to be told by.) */
const says = (frame: HTMLElement, data: unknown, origin = "null") => {
    if (!(frame as HTMLIFrameElement).contentWindow) Object.defineProperty(frame, "contentWindow", { value: { of: frame } });
    window.dispatchEvent(new MessageEvent("message", { data, origin, source: (frame as HTMLIFrameElement).contentWindow as unknown as MessageEventSource }));
};
const narrowScreen = () => vi.spyOn(window, "matchMedia").mockImplementation((query) => ({ matches: /max-width: 700px/.test(query) }) as MediaQueryList);

beforeEach(() => {
    document.body.innerHTML = '<main id="page"></main>';
    window.history.replaceState(null, "", "#");
    inHome.opened.length = 0;
    inHome.called.length = 0;
});
afterEach(() => void vi.restoreAllMocks());

describe("the path and the tabs", () => {
    it("says network / Accounts / account, and the three tabs in order: Profile, Security, Services", async () => {
        await open({ network: "psinet", user: "alice1" });
        expect(words("path")).toBe("psinet/Accounts/alice1");
        expect([...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent)).toEqual(["Profile", "Security", "Services"]);
        expect(at("tab-services")!.getAttribute("aria-selected")).toBe("true");
        expect(at("tab-profile")!.getAttribute("aria-selected")).toBe("false");
    });

    it("nobody signed in: one thing to do, and nothing of any account", async () => {
        const { dummy } = await open({ user: "", requests: [request("r1", "shop", "alice1")] });
        expect(primaries()).toEqual(["sign-in"]);
        expect(at("sign-in")!.getAttribute("href")).toBe("#sign-in");
        expect(document.querySelector('[role="tab"]')).toBeNull();
        expect(at("request")).toBeNull();
        expect(words("path")).toBe("psinet/Accounts");
        // Nothing of any account is watched.
        expect(dummy.watched).toEqual([]);
        expect(dummy.open()).toEqual([]);
    });

    it("another account signs in: nothing of the one before is shown, not for a moment; its own is watched, and nothing of the one before still is", async () => {
        const { dummy, page } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1")], trusted: [{ account: "alice1", app: "market", since: 1_779_000_000 }] });
        expect(at("request")).not.toBeNull();
        dummy.watched.length = 0;
        // (No watch is answered for now: what the page shows is what it kept.)
        dummy.say({ silent: true });
        dummy.signIn("bob42");
        // At once, before any watch said anything of bob42: alice1's request is not bob42's to answer.
        expect(at("request")).toBeNull();
        expect(all("trusted-row")).toEqual([]);
        expect(words("path")).toBe("psinet/Accounts/bob42");
        expect(at("trusted-empty")).toBeNull();
        dummy.say({ silent: false });
        await page.idle();
        expect(at("request")).toBeNull();
        expect([...dummy.watched].sort()).toEqual(["pageRequests", "profile bob42", "requests", "services bob42", "slots bob42", "trusted", "trustedPages"]);
        expect(dummy.open().sort()).toEqual(["pageRequests", "profile bob42", "requests", "services bob42", "slots bob42", "trusted", "trustedPages"]);
    });
});

const request = (id: string, app: string, account: string): Asking => ({
    id,
    app,
    account,
    codeHash: "ab".repeat(32),
    size: 2048,
    question: question(app, account),
    always: always(app),
    askedAt: 1_780_000_000,
});


describe("another app asks", () => {
    it("the question is the plugin's, exactly, and is the one thing on the page", async () => {
        await open({ user: "alice1", requests: [request("r1", "shop", "alice1")] });
        expect(words("request-question")).toBe("Allow shop to replace the program of alice1?");
        expect(at("request-always")!.parentElement!.textContent).toBe("Always trust shop for this");
        expect((at("request-always") as HTMLInputElement).checked).toBe(false);
        expect(words("request-allow")).toBe("Allow");
        expect(words("request-decline")).toBe("Don't allow");
        expect(primaries()).toEqual(["request-allow"]);
        expect(document.querySelector('[role="tab"]')).toBeNull();
        expect(at("services")).toBeNull();
        expect(words("details")).toContain("2.0 KB (2048 bytes)");
        expect((at("details") as HTMLDetailsElement).open).toBe(false);
        // Which hash a request shows: the chain's, of the code as it is stored; no file's. The size is what the app
        // STATED for the code, and is named so (the plugin's terminal view says the same: cli-view model.rs): nothing
        // here checked it, and nothing here says the code is a program.
        const rows = [...at("details")!.querySelectorAll("dt")].map((name) => [name.textContent, name.nextElementSibling!.textContent]);
        expect(rows.slice(1)).toEqual([
            ["Size stated for the code", "2.0 KB (2048 bytes)"],
            ["Code hash (SHA-256 of the stored code)", Array(16).fill("abab").join(" ")],
        ]);
    });

    it("Allow, this once: the answer is once, the app is not trusted, and the tabs are back", async () => {
        const { dummy, press } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1")] });
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 allow"]);
        expect(at("request")).toBeNull();
        expect(words("trusted-empty")).toBe("No app is trusted.");
        expect(at("tab-services")!.getAttribute("aria-selected")).toBe("true");
        // Asked again later, it is asked about again.
        expect(dummy.appAsks("shop", "alice1")).not.toBe("");
    });

    it("Allow with the box ticked: the app is trusted from then on, listed, and not asked about again", async () => {
        const { dummy, press, page } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1")] });
        at("request-always")!.click();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 allow always"]);
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["shop"]);
        expect(dummy.appAsks("shop", "alice1")).toBe("");
        await page.idle();
        expect(at("request")).toBeNull();
    });

    it("Don't allow is a refusal even with the box ticked, and the box is clear for the next request", async () => {
        const { dummy, press } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1"), request("r2", "market", "alice1")] });
        expect(words("request-more")).toBe("1 more request waits after this one.");
        at("request-always")!.click();
        await press("request-decline");
        expect(dummy.did).toEqual(["answer r1 refuse"]);
        // The next one, with nothing carried over.
        expect(words("request-question")).toBe("Allow market to replace the program of alice1?");
        expect((at("request-always") as HTMLInputElement).checked).toBe(false);
        expect(at("request-more")).toBeNull();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 refuse", "answer r2 allow"]);
        expect(words("trusted-empty")).toBe("No app is trusted.");
    });

    it("a request that comes while the page is open is shown; the one the client presents comes first", async () => {
        const { dummy, page } = await open({ user: "alice1" });
        expect(at("request")).toBeNull();
        dummy.appAsks("shop", "alice1");
        const second = dummy.appAsks("market", "alice1");
        await page.idle();
        expect(words("request-question")).toBe("Allow shop to replace the program of alice1?");
        dummy.present(second);
        await page.idle();
        expect(words("request-question")).toBe("Allow market to replace the program of alice1?");
    });

    it("an answer that failed says why and leaves the question to be answered", async () => {
        const { dummy, press } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1")] });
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

/** A folder's id, as the plugin's row carries it (the page shows the text it is handed). */
const FOLDER_ID = "bafybeiarceirceirceirceirceirceirceirceirceirceirceirceirce";
/** A request to publish an account's pages, in the plugin's words. */
const pagesRequest = (id: string, app: string, account: string, askedAt = 1_780_000_000): AskingPages => ({
    id,
    app,
    account,
    question: pagesQuestion(app, account),
    note: pagesNote(account),
    always: pagesAlways(app, account),
    folderId: FOLDER_ID,
    askedAt,
});
/** A request to take an account's pages down: the plugin has no "always" for it, and it names no folder. */
const takeDown = (id: string, app: string, account: string, askedAt = 1_780_000_000): AskingPages => ({ id, app, account, question: noPagesQuestion(app, account), note: noPagesNote(account), always: "", folderId: "", askedAt });
/** The names of what Details lists. */
const detailNames = () => [...at("details")!.querySelectorAll("dt")].map((name) => name.textContent);

// One thing is held by each test, so that a fault shows at its own line.
describe("another app asks about an account's pages", () => {
    it("the question, the line under it and the box are the plugin's words, and it is the one thing on the page", async () => {
        await open({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        expect([words("request-question"), words("request-does"), at("request-always")!.parentElement!.textContent, primaries(), document.querySelector('[role="tab"]')]).toEqual([
            "Allow shop to publish the pages of alice1?",
            "Everyone who opens alice1 gets these pages.",
            "Always trust shop to publish the pages of alice1",
            ["request-allow"],
            null,
        ]);
    });

    it("its Details say when it was asked and the folder's id as the plugin's row carries it, and nothing of a program", async () => {
        await open({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        expect([...at("details")!.querySelectorAll("dt")].map((name) => [name.textContent, name.nextElementSibling!.textContent])).toEqual([
            ["Asked", new Date(1_780_000_000 * 1000).toLocaleString(undefined, { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" })],
            ["Folder id", FOLDER_ID],
        ]);
    });

    it("a request to take pages down has the plugin's question and line, and no box to remember it by", async () => {
        await open({ user: "alice1", pageRequests: [takeDown("p1", "shop", "alice1")] });
        expect([words("request-question"), words("request-does"), at("request-always")]).toEqual(["Allow shop to take down the pages of alice1?", "alice1 will have no pages.", null]);
    });

    it("a request to take pages down names no folder", async () => {
        await open({ user: "alice1", pageRequests: [takeDown("p1", "shop", "alice1")] });
        expect(detailNames()).toEqual(["Asked"]);
    });

    it("a box ticked for another request is not said for a request that has no box", async () => {
        const { dummy, press, page } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1")], pageRequests: [takeDown("p1", "market", "alice1", 1_780_000_500)] });
        at("request-always")!.click();
        dummy.present("p1");
        await page.idle();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer p1 allow"]);
    });

    it("requests of both kinds wait together: the oldest is shown first, and the rest are counted together", async () => {
        await open({ user: "alice1", requests: [request("r1", "shop", "alice1")], pageRequests: [pagesRequest("p1", "market", "alice1", 1_779_999_000)] });
        expect([words("request-question"), words("request-more")]).toEqual(["Allow market to publish the pages of alice1?", "1 more request waits after this one."]);
    });

    it("Allow with the box ticked: the app is trusted to publish, in a list of its own, and is not among the apps trusted with the program", async () => {
        const { dummy, press } = await open({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        at("request-always")!.click();
        await press("request-allow");
        expect([dummy.did, all("trusted-pages-row").map((row) => row.dataset.app), all("trusted-row").length, at("request")]).toEqual([["answer p1 allow always"], ["shop"], 0, null]);
    });

    it("an answer that was taken leaves the question on the page, not to be pressed again, until the watch says it is gone", async () => {
        const { dummy, press, page } = await open({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        dummy.say({ silent: true });
        await press("request-allow");
        const taken = [words("request-question"), (at("request-allow") as HTMLButtonElement).disabled];
        dummy.say({ silent: false });
        await page.idle();
        expect([taken, at("request")]).toEqual([["Allow shop to publish the pages of alice1?", true], null]);
    });

    it("what the list of requests about a program says does not give a taken answer about pages back to be pressed", async () => {
        const dummy = makeDummy({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        let push: Parameters<typeof dummy.watchRequests>[0] = () => {};
        dummy.watchRequests = (onItem) => {
            push = onItem;
            return () => {};
        };
        const page = mount(document.getElementById("page")!, dummy, "services");
        await page.idle();
        dummy.say({ silent: true });
        at("request-allow")!.click();
        await page.idle();
        push({ pending: false, followed: true, data: [] });
        expect((at("request-allow") as HTMLButtonElement).disabled).toBe(true);
    });

    it("a watch of the requests about pages that failed says why on the question", async () => {
        const { dummy, page } = await open({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        dummy.fail("pageRequests", "It could not be read.");
        await page.idle();
        expect(all("live-error", at("request")!).map((note) => note.textContent)).toEqual(["It could not be read."]);
    });

    it("another account signs in: the request about the pages of the one before is not shown, not for a moment", async () => {
        const { dummy } = await open({ user: "alice1", pageRequests: [pagesRequest("p1", "shop", "alice1")] });
        dummy.say({ silent: true });
        dummy.signIn("bob42");
        expect(at("request")).toBeNull();
    });
});

describe("the apps trusted to publish pages", () => {
    const trustedPages = [
        { account: "alice1", app: "shop", kind: 9, since: 1_779_000_000 },
        { account: "acme24", app: "market", kind: 9, since: 1_779_100_000 },
    ];

    it("are no list at all while there is none", async () => {
        await open({ user: "alice1" });
        expect([at("trusted-pages"), words("trusted-empty")]).toEqual([null, "No app is trusted."]);
    });

    it("are a list of their own, each with the account it is trusted for and since when", async () => {
        await open({ user: "alice1", trustedPages });
        expect([at("trusted-pages")!.querySelector("h2")!.textContent, all("trusted-pages-row").map((row) => row.textContent), all("trusted-row").length]).toEqual([
            "Apps you always trust to publish pages",
            [`@shopfor @alice1, since ${day(1_779_000_000)}Remove`, `@marketfor @acme24, since ${day(1_779_100_000)}Remove`],
            0,
        ]);
    });

    it("Remove takes that one back with the kind its row carries, and no other, nor a trust with the program", async () => {
        const { dummy, page } = await open({ user: "alice1", trusted: [{ account: "acme24", app: "market", since: 1_779_000_000 }], trustedPages });
        all("trusted-pages-remove")[1].click();
        await page.idle();
        expect([dummy.did, all("trusted-pages-row").map((row) => row.dataset.app), all("trusted-row").map((row) => row.dataset.app)]).toEqual([["distrust-entry acme24 market 9"], ["shop"], ["market"]]);
    });

    it("Remove takes nothing off the list by itself: the row stays, its Remove taken, until the watch says it is gone", async () => {
        const { dummy, press, page } = await open({ user: "alice1", trustedPages: [trustedPages[0]] });
        dummy.say({ silent: true });
        await press("trusted-pages-remove");
        const taken = [all("trusted-pages-row").length, (at("trusted-pages-remove") as HTMLButtonElement).disabled];
        dummy.say({ silent: false });
        await page.idle();
        expect([taken, at("trusted-pages")]).toEqual([[1, true], null]);
    });

    it("what the list of apps trusted with the program says does not give a taken Remove back to be pressed", async () => {
        const dummy = makeDummy({ user: "alice1", trustedPages: [trustedPages[0]] });
        let push: Parameters<typeof dummy.watchTrusted>[0] = () => {};
        dummy.watchTrusted = (onItem) => {
            push = onItem;
            return () => {};
        };
        const page = mount(document.getElementById("page")!, dummy, "services");
        await page.idle();
        dummy.say({ silent: true });
        at("trusted-pages-remove")!.click();
        await page.idle();
        push({ pending: false, followed: true, data: [] });
        expect((at("trusted-pages-remove") as HTMLButtonElement).disabled).toBe(true);
    });

    it("a Remove that failed says why under that list, and can be pressed again", async () => {
        const { press } = await open({ user: "alice1", trustedPages: [trustedPages[0]], fails: (did) => (did.startsWith("distrust-entry") ? "It could not be taken back." : null) });
        await press("trusted-pages-remove");
        expect([words("trusted-pages-note"), (at("trusted-pages-remove") as HTMLButtonElement).disabled, at("trusted-note")]).toEqual(["It could not be taken back.", false, null]);
    });

    it("a watch of them that failed says why on the Services tab", async () => {
        const { dummy, page } = await open({ user: "alice1" });
        dummy.fail("trustedPages", "It could not be read.");
        await page.idle();
        expect(all("live-error").map((note) => note.textContent)).toEqual(["It could not be read."]);
    });

    it("another account signs in: the trusts of the one before are not shown, not for a moment", async () => {
        const { dummy } = await open({ user: "alice1", trustedPages: [trustedPages[0]] });
        dummy.say({ silent: true });
        dummy.signIn("bob42");
        expect(at("trusted-pages")).toBeNull();
    });

    it("the live page answers a request about pages and takes a trust to publish back by the plugin's calls, with the row's own kind", async () => {
        const { hooks: live } = await import("./hooks-live");
        const page = mount(document.getElementById("page")!, live, "services");
        await page.idle();
        liveQuery("trusted-pages").onItem({ block: 0, pending: false, followed: true, answer: fixture("trusted-pages.one.answer") });
        await page.idle();
        at("trusted-pages-remove")!.click();
        await page.idle();
        liveQuery("page-requests").onItem({ block: 0, pending: false, followed: true, answer: fixture("page-requests.two.answer") });
        await page.idle();
        at("request-allow")!.click();
        await page.idle();
        page.stop();
        expect(inHome.called).toEqual(['distrust_entry {"account":"alice","app":"workshop","kind":1}', 'answer_request {"id":"p1","allow":true,"always":false}']);
    });
});

describe("what is shown is what the watches say", () => {
    it("a list is drawn again from the item its watch is handed, and from nothing else", async () => {
        const dummy = makeDummy({ user: "alice1" });
        let push: Parameters<typeof dummy.watchTrusted>[0] = () => {};
        // (The page's own watch, and nothing answers it but this test.)
        dummy.watchTrusted = (onItem) => {
            push = onItem;
            return () => {};
        };
        const page = mount(document.getElementById("page")!, dummy, "services");
        await page.idle();
        // Not said yet: neither a row nor "none".
        expect(all("trusted-row")).toEqual([]);
        expect(at("trusted-empty")).toBeNull();
        expect(at("panel")!.getAttribute("aria-busy")).toBe("true");
        push({ pending: false, followed: true, data: [{ account: "alice1", app: "market", since: 1_779_000_000 }] });
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["market"]);
        expect(at("panel")!.hasAttribute("aria-busy")).toBe(false);
        push({ pending: false, followed: true, data: [{ account: "alice1", app: "market", since: 1_779_000_000 }, { account: "alice1", app: "shop", since: 1_779_500_000 }] });
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["market", "shop"]);
        push({ pending: false, followed: true, data: [] });
        expect(all("trusted-row")).toEqual([]);
        expect(words("trusted-empty")).toBe("No app is trusted.");
        // The page asked for nothing to get there, and opened no watch again.
        expect(dummy.did).toEqual([]);
        expect(dummy.watched.filter((what) => what === "requests")).toEqual(["requests"]);
    });

    it("the person's decision changes nothing on the page by itself: the question stays, taken, until the watch says it is gone", async () => {
        const { dummy, press, page } = await open({ user: "alice1", requests: [request("r1", "shop", "alice1")] });
        dummy.say({ silent: true });
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 allow"]);
        expect(words("request-question")).toBe("Allow shop to replace the program of alice1?");
        expect((at("request-allow") as HTMLButtonElement).disabled).toBe(true);
        expect((at("request-decline") as HTMLButtonElement).disabled).toBe(true);
        dummy.say({ silent: false });
        await page.idle();
        expect(at("request")).toBeNull();
    });

    it("Remove takes nothing off the list by itself: the row stays, its Remove taken, until the watch says it is gone", async () => {
        const { dummy, press, page } = await open({ user: "alice1", trusted: [{ account: "alice1", app: "market", since: 1_779_000_000 }] });
        dummy.say({ silent: true });
        await press("trusted-remove");
        expect(dummy.did).toEqual(["distrust alice1 market"]);
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["market"]);
        expect((at("trusted-remove") as HTMLButtonElement).disabled).toBe(true);
        dummy.say({ silent: false });
        await page.idle();
        expect(all("trusted-row")).toEqual([]);
    });

    it("what is not kept current says so with one mark, on the tab it is on and on the question; what is, has no mark", async () => {
        const { dummy, page, press } = await open({ user: "alice1" });
        expect(at("not-live")).toBeNull();
        dummy.say({ followed: false });
        await page.idle();
        expect(all("not-live").map((mark) => mark.textContent)).toEqual(["Not live"]);
        await press("tab-profile");
        expect(all("not-live").length).toBe(1);
        dummy.appAsks("shop", "alice1");
        await page.idle();
        expect(at("not-live", at("request")!)).not.toBeNull();
        dummy.say({ followed: true });
        await page.idle();
        expect(at("not-live")).toBeNull();
    });

    it("a watch that failed says why, once, and keeps what it said before: no list is said to be empty by it", async () => {
        const { dummy, page } = await open({ user: "alice1", trusted: [{ account: "alice1", app: "market", since: 1_779_000_000 }] });
        dummy.fail("trusted", "It could not be read.");
        await page.idle();
        expect(all("live-error").map((note) => note.textContent)).toEqual(["It could not be read."]);
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["market"]);
        expect(at("trusted-empty")).toBeNull();
    });

    it("something on its way to the network marks the tab as busy, and no longer when it has arrived", async () => {
        const { dummy, page } = await open({ user: "alice1" });
        expect(at("panel")!.hasAttribute("aria-busy")).toBe(false);
        dummy.say({ pending: true });
        await page.idle();
        expect(at("panel")!.getAttribute("aria-busy")).toBe("true");
        dummy.say({ pending: false });
        await page.idle();
        expect(at("panel")!.hasAttribute("aria-busy")).toBe(false);
    });

    it("THE CONTRACT HAS NO CALL THAT READS: what was read once is watched, and nothing says 'something changed'", async () => {
        const { hooks: live } = await import("./hooks-live");
        for (const hooks of [live, makeDummy()] as object[]) {
            for (const gone of ["profile", "slots", "services", "authServices", "person", "requests", "pendingRequest", "trusted", "onChange"]) expect(gone in hooks, gone).toBe(false);
            for (const watch of ["watchProfile", "watchSlots", "watchServices", "watchAuthServices", "watchPerson", "watchRequests", "watchTrusted", "watchPageRequests", "watchTrustedPages"]) expect(typeof (hooks as Record<string, unknown>)[watch], watch).toBe("function");
        }
        // And the page's module of the plugin names no method that reads, and listens for no event.
        const plugin_ = fs.readFileSync(path.resolve(__dirname, "plugin-live.ts"), "utf8");
        expect(plugin_.match(/^ {4}(\w+): \{ args:/gm)).toEqual(["    answer_request: { args:", "    distrust: { args:", "    distrust_entry: { args:"]);
        for (const file of ["plugin-live.ts", "hooks-live.ts", "page.ts"]) expect(fs.readFileSync(path.resolve(__dirname, file), "utf8")).not.toMatch(/requests_changed|trust_changed|setInterval|setTimeout|\.on\(/);
    });
});

describe("the trusted apps", () => {
    it("are listed, and Remove takes that one back and no other", async () => {
        const trusted = [
            { account: "alice1", app: "shop", since: 1_779_000_000 },
            { account: "alice1", app: "market", since: 1_779_100_000 },
        ];
        const { dummy, page } = await open({ user: "alice1", trusted });
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["shop", "market"]);
        expect(all("trusted-remove").map((b) => b.getAttribute("aria-label"))).toEqual(["Remove shop from the apps you always trust", "Remove market from the apps you always trust"]);
        // No row's button is the page's primary action.
        expect(primaries()).toEqual(["services-list"]);

        all("trusted-remove")[1].click();
        await page.idle();
        expect(dummy.did).toEqual(["distrust alice1 market"]);
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["shop"]);
        // It is asked about again; the other is still trusted.
        expect(dummy.appAsks("market", "alice1")).not.toBe("");
        expect(dummy.appAsks("shop", "alice1")).toBe("");
    });
});

describe("the Profile tab", () => {
    it("says who the account is: picture or initial, name, words, when and by whom, what kind, and why you may act as it", async () => {
        await open({}, "profile");
        expect(words("profile-initial")).toBe("A");
        expect(words("profile-display-name")).toBe("Alice Liddell");
        expect(words("profile-name")).toBe("@alice1");
        expect(words("profile-bio")).toBe("Curiouser and curiouser.");
        expect(words("profile-created")).toBe(`Created ${day(sampleWorld().alice1.created)}.`);
        expect(words("profile-invited")).toBe("Invited by @bob42.");
        expect(at("profile-kind")).toBeNull();
        expect(words("profile-access")).toBe("Signed in");
        // Nothing here is the page's primary action, and nothing leads out of the page.
        expect(primaries()).toEqual([]);
        expect(document.querySelector("#page a")).toBeNull();
    });

    it("an account that runs a service says so in one line that opens its Services tab; one of several owners is told that is why", async () => {
        const { press } = await open({}, "profile", "acme24");
        expect(words("path")).toBe("psinet/Accounts/acme24");
        expect(words("profile-display-name")).toBe("Acme Inc.");
        expect(words("profile-created")).toBe(`Created ${day(sampleWorld().acme24.created)} by @alice1.`);
        expect(at("profile-invited")).toBeNull();
        expect(words("profile-kind")).toBe("Services");
        expect(words("profile-access")).toBe("One of its owners");
        await press("profile-to-services");
        expect(at("tab-services")!.getAttribute("aria-selected")).toBe("true");
        expect(words("services-status")).toContain("@acme24 runs a service, since ");
    });

    it("an account its creator still holds says: you own and manage it", async () => {
        await open({}, "profile", "teaparty3");
        expect(words("profile-access")).toBe("Owner · Manager");
        // No name and no words yet: the one action offers to add them.
        expect(at("profile-display-name")).toBeNull();
        expect(words("about-edit")).toBe("Add a name and a few words");
    });

    it("the name and the words are edited in place: sent on Save only, as typed, and shown", async () => {
        const { dummy, press, type } = await open({}, "profile");
        await press("about-edit");
        expect((at("about-name") as HTMLInputElement).value).toBe("Alice Liddell");
        expect(primaries()).toEqual(["about-save"]);
        await type("about-name", "  Alice L. ");
        await type("about-bio", "Down the rabbit hole.");
        expect(dummy.did).toEqual([]);
        await press("about-save");
        expect(dummy.did).toEqual(['about alice1 ["Alice L.","Down the rabbit hole."]']);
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
        const { dummy, press, type } = await open({ fails: () => fails }, "profile");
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
        const { dummy, press } = await open({}, "profile");
        expect(all("related-row").map((row) => [row.dataset.account, row.querySelector("small")!.textContent])).toEqual([
            ["acme24", "One of its owners"],
            ["croquet5", "One of its owners"],
            ["teaparty3", "Owns and manages it"],
        ]);
        expect(at("viewing")).toBeNull();
        dummy.watched.length = 0;
        await press("related-row", 2);
        expect(words("path")).toBe("psinet/Accounts/teaparty3");
        expect(words("profile-name")).toBe("@teaparty3");
        expect(window.location.hash).toBe("#teaparty3/profile");
        expect(dummy.watched).toContain("profile teaparty3");
        expect(dummy.watched).toContain("slots teaparty3");
        // The account that was shown is watched no more; the person's own decisions still are.
        expect(dummy.open().sort()).toEqual(["pageRequests", "profile teaparty3", "requests", "services teaparty3", "slots teaparty3", "trusted", "trustedPages"]);
        expect(words("related-empty")).toBe("None.");
        expect(words("viewing")).toContain("You are signed in as @alice1.");
        await press("back");
        expect(words("path")).toBe("psinet/Accounts/alice1");
        expect(window.location.hash).toBe("#profile");
    });
});

describe("going from one account to another", () => {
    it("an answer about an account that is no longer shown is dropped, however late it comes", async () => {
        const dummy = makeDummy();
        const watchProfile = dummy.watchProfile;
        let late: () => void = () => {};
        // acme24's watch says something more after the person is back on their own account (its stop is not heard).
        dummy.watchProfile = (account, onItem) => {
            let said: Parameters<typeof onItem>[0] | undefined;
            const stop = watchProfile(account, (item) => {
                said = item;
                onItem(item);
            });
            if (account === "acme24") late = () => onItem(said!);
            return stop;
        };
        const page = mount(document.getElementById("page")!, dummy, "profile", "acme24");
        await page.idle();
        expect(words("profile-name")).toBe("@acme24");
        page.show("", "profile");
        await page.idle();
        late();
        await page.idle();
        expect(words("profile-name")).toBe("@alice1");
        expect(words("profile-display-name")).toBe("Alice Liddell");
        expect(words("profile-access")).toBe("Signed in");
    });

    it("a change half made for one account is not carried to the next", async () => {
        const { page, press, pick, both } = await open({}, "security", "teaparty3");
        await both();
        await press("slot-change-owner");
        await pick("auth-multi");
        expect(at("flow")).not.toBeNull();
        page.show("acme24", "security");
        await page.idle();
        expect(at("flow")).toBeNull();
        expect(words("slot-brief", owner())).toContain("Shared accounts");
        page.show("teaparty3", "security");
        await page.idle();
        expect(at("flow")).toBeNull();
    });
});

/** What a card says outside its Details, its frame's title bar and its one-line chips: there is to be none of it. */
const sentences = (card: HTMLElement) => [...card.querySelectorAll<HTMLElement>("p:not(.summary)")].map((one) => one.textContent);

describe("the Security tab: the Owner card and the Manager card", () => {
    it("a person's account: the owner and the manager each hold Keys, each with its own card and its own frame; no sentence explains either", async () => {
        const { both } = await open({}, "security");
        expect([...document.querySelectorAll("#page section h2 .disclosure-title")].map((h) => h.textContent)).toEqual(["Owner", "Manager"]);
        await both();
        for (const card of [owner(), manager()]) {
            expect(words("holder-service", card)).toBe("KeysBy @producers");
            expect(at("holder-service", card)!.dataset.service).toBe("auth-sig");
            // The service is known by its icon, not by a paragraph about it.
            expect(at("holder-service", card)!.querySelector("img.icon")!.getAttribute("src")).toBe(AUTH_SERVICES[0].icon);
            expect(words("service-summary", card)).toBe("Passkey");
            expect(at("panel-frame", card)).not.toBeNull();
            expect(sentences(card)).toEqual([]);
        }
        // Each side has its own frame: the owner's is not the manager's.
        expect(at("panel-frame", owner())!.getAttribute("src")).not.toBe(at("panel-frame", manager())!.getAttribute("src"));
        expect(outsideDetails()).not.toMatch(/day to day|control|authority|team|passkeys and keys/i);
        // The service's account is said inside Details only.
        expect(outsideDetails()).not.toContain("auth-sig");
        expect(words("details", owner())).toContain("auth-sig");
        // Changing either is offered, and neither is the page's primary action.
        expect(all("slot-change-owner").length + all("slot-change-manager").length).toBe(2);
        expect(primaries()).toEqual([]);
    });

    it("the manager is never said to be the same as the owner: on every account it has its own holder's card, even where the two are one", async () => {
        for (const account of Object.keys(sampleWorld())) {
            document.body.innerHTML = '<main id="page"></main>';
            const { both } = await open({}, "security", account);
            await both();
            expect(all("holder-service", manager()).length + all("holder-person", manager()).length, account).toBe(1);
            expect(all("holder-service", owner()).length + all("holder-person", owner()).length, account).toBe(1);
            expect(document.getElementById("page")!.textContent, account).not.toMatch(/the same as/i);
            expect(sentences(manager()), account).toEqual([]);
        }
    });

    it("a shared account: people hold each side through a service, each side with its own one line and its own frame", async () => {
        const { both } = await open({}, "security", "acme24");
        await both();
        expect(words("holder-service", owner())).toBe("Shared accountsBy @producers");
        expect(words("service-summary", owner())).toBe("3 people, any 2");
        expect(words("holder-service", manager())).toBe("Shared accountsBy @producers");
        expect(words("service-summary", manager())).toBe("2 people, any 1");
        expect(at("panel-frame", owner())!.getAttribute("src")).not.toBe(at("panel-frame", manager())!.getAttribute("src"));
        // What waits for the other owners is said, in its words.
        expect(all("waiting-row").map((row) => row.textContent)).toEqual(["Make @gina77 the manager. Asked by @dave22; 1 of the 2 approvals it needs."]);
    });

    it("an account its creator holds: the owner is the person, marked as you, and so is the manager, on a card of its own; a person has no frame", async () => {
        const { both } = await open({}, "security", "teaparty3");
        await both();
        for (const card of [owner(), manager()]) {
            const person = at("holder-person", card)!;
            expect(person.dataset.account).toBe("alice1");
            expect(person.textContent).toBe("AAlice Liddell You@alice1");
            expect(words("holder-you", card)).toBe("You");
            expect(at("panel-frame", card)).toBeNull();
            expect(at("service-page", card)).toBeNull();
        }
        expect(at("waiting")).toBeNull();
    });

    it("shows no keys, recovery, members or approvals of its own: only the one line the service reports", async () => {
        for (const account of ["alice1", "acme24", "croquet5", "teaparty3"]) {
            document.body.innerHTML = '<main id="page"></main>';
            const { both } = await open({}, "security", account);
            await both();
            for (const absent of ["passkeys", "key-types", "recovery", "member-row", "team-stepper", "member-weight", "pending-approve"]) expect(at(absent), `${account} ${absent}`).toBeNull();
            expect(document.querySelectorAll("#page input, #page select, #page textarea").length, account).toBe(0);
        }
    });

    it("one who is not the owner is offered no Change, with no sentence about it and nothing greyed out", async () => {
        const { both } = await open({}, "security", "bob42");
        await both();
        expect(at("holder-service", owner())).not.toBeNull();
        expect(at("slot-change-owner")).toBeNull();
        expect(at("slot-change-manager")).toBeNull();
        expect(document.querySelector("#page button:disabled")).toBeNull();
        expect(sentences(owner()).concat(sentences(manager()))).toEqual([]);
    });
});

describe("the Owner and Manager cards open and close", () => {
    it("the header is the control: closed it says who holds the side, by icon, name and the one line; pressed it opens, and again closes", async () => {
        const { press } = await open({}, "security");
        // On a wide screen the Manager is open and the Owner closed.
        expect(at("slot-toggle-owner")!.getAttribute("aria-expanded")).toBe("false");
        expect(at("slot-toggle-manager")!.getAttribute("aria-expanded")).toBe("true");
        // The whole header is one button, inside the heading.
        expect(at("slot-toggle-owner")!.tagName).toBe("BUTTON");
        expect(at("slot-toggle-owner")!.parentElement!.tagName).toBe("H2");
        expect(owner().children.length).toBe(1);
        const brief = at("slot-brief", owner())!;
        expect(brief.textContent).toBe("KeysPasskey");
        expect(brief.querySelector("img.icon")!.getAttribute("src")).toBe(AUTH_SERVICES[0].icon);
        expect(at("slot-brief", manager())).toBeNull();
        await press("slot-toggle-owner");
        expect(at("slot-toggle-owner")!.getAttribute("aria-expanded")).toBe("true");
        expect(at("slot-brief", owner())).toBeNull();
        expect(at("holder-service", owner())).not.toBeNull();
        expect(at("panel-frame", owner())).not.toBeNull();
        await press("slot-toggle-owner");
        expect(at("slot-toggle-owner")!.getAttribute("aria-expanded")).toBe("false");
        expect(at("holder-service", owner())).toBeNull();
        expect(at("slot-brief", owner())!.textContent).toBe("KeysPasskey");
    });

    it("what was opened and closed is remembered while the page is open", async () => {
        const { press } = await open({}, "security");
        await press("slot-toggle-owner");
        await press("slot-toggle-manager");
        await press("tab-services");
        await press("tab-security");
        expect(at("slot-toggle-owner")!.getAttribute("aria-expanded")).toBe("true");
        expect(at("slot-toggle-manager")!.getAttribute("aria-expanded")).toBe("false");
        expect(at("slot-brief", manager())!.textContent).toBe("KeysPasskey");
    });

    it("on a narrow screen both are closed at first; a closed header names a person as it names a service", async () => {
        narrowScreen();
        await open({}, "security", "acme24");
        expect(document.querySelector("#page iframe")).toBeNull();
        expect(all("slot-brief").map((brief) => brief.textContent)).toEqual(["Shared accounts3 people, any 2", "Shared accounts2 people, any 1"]);
        document.body.innerHTML = '<main id="page"></main>';
        await open({}, "security", "teaparty3");
        expect(all("slot-brief").map((brief) => brief.textContent)).toEqual(["AAlice Liddell", "AAlice Liddell"]);
        // A service with no one line is still named.
        document.body.innerHTML = '<main id="page"></main>';
        await open({}, "security", "croquet5");
        expect(all("slot-brief").map((brief) => brief.textContent)).toEqual(["Members' vote12 members, more than half", "HHardware Guard"]);
    });
});

describe("the auth service's own panel, in place", () => {
    it("is a frame of its own whose title bar is the service's icon and name and nothing else, with a way to its full page; it may run as its own site and nothing more, with no passkey", async () => {
        const { both } = await open({ panel: (service, account, slot) => ({ address: `about:blank#${service}/${account}/${slot}`, origin: "null" }) }, "security", "acme24");
        await both();
        const wrap = at("panel-owner")!;
        const bar = at("panel-bar", wrap)!;
        // The bar: icon, name, the way out. Its words are the service's name, exactly.
        expect([...bar.children].map((child) => child.tagName)).toEqual(["IMG", "SPAN", "A"]);
        expect(bar.textContent).toBe("Shared accounts");
        expect(bar.querySelector("img")!.getAttribute("src")).toBe(AUTH_SERVICES[1].icon);
        // And the frame is the bar and the service's page: no word of the page's own around it.
        expect([...wrap.children].map((child) => child.tagName)).toEqual(["DIV", "IFRAME"]);
        expect(wrap.textContent).toBe("Shared accounts");
        const frame = at("panel-frame", owner()) as HTMLIFrameElement;
        // The address is the hooks', for this service, this account and this side.
        expect(frame.getAttribute("src")).toBe("about:blank#auth-multi/acme24/owner");
        expect(at("panel-frame", manager())!.getAttribute("src")).toBe("about:blank#auth-multi/acme24/manager");
        expect(frame.getAttribute("sandbox")).toBe("allow-scripts allow-same-origin");
        expect(PANEL_SANDBOX).not.toMatch(/top-navigation|popups|forms|modals|downloads/);
        expect(frame.getAttribute("allow")).toBe(PANEL_ALLOW);
        expect(PANEL_ALLOW).toContain("publickey-credentials-get 'none'");
        expect(PANEL_ALLOW).toContain("publickey-credentials-create 'none'");
        expect(frame.title).toBe("Shared accounts: the owner of acme24");
        // Its own page is a second way: an icon that says in words where it leads, never the primary action.
        const out = at("service-page", owner())!;
        expect(out.textContent).toBe("");
        expect(out.getAttribute("aria-label")).toBe("Open Shared accounts for acme24 as a full page");
        expect(out.getAttribute("href")).toBe("https://auth-multi.psinet.example/#/acme24");
        expect(primaries()).toEqual([]);
    });

    it("the one thing taken from it is a height: a number, clamped, from that frame and its origin only", async () => {
        await open({}, "security");
        const frame = at("panel-frame") as HTMLIFrameElement;
        expect(frame.style.height).toBe(`${PANEL_HEIGHT.first}px`);
        says(frame, 512.4);
        expect(frame.style.height).toBe("512px");
        // Too tall, too short: held to the limits.
        says(frame, 100_000);
        expect(frame.style.height).toBe(`${PANEL_HEIGHT.most}px`);
        says(frame, 3);
        expect(frame.style.height).toBe(`${PANEL_HEIGHT.least}px`);
        says(frame, 400);
        // Nothing else is read: not words, not an object, not a number from elsewhere.
        const before = document.getElementById("page")!.innerHTML;
        for (const data of ["900", { height: 900 }, { type: "height", height: 900 }, NaN, Infinity, null, [900]]) says(frame, data);
        says(frame, 900, "https://evil.example");
        window.dispatchEvent(new MessageEvent("message", { data: 900, origin: "null", source: window as unknown as MessageEventSource }));
        expect(frame.style.height).toBe("400px");
        expect(document.getElementById("page")!.innerHTML).toBe(before);
        expect([panelHeight(250.6), panelHeight("250"), panelHeight(-5), panelHeight(NaN)]).toEqual([251, null, PANEL_HEIGHT.least, null]);
    });

    it("a service the producers do not stand behind is never embedded, whatever the hooks say of a panel: a mark, and a way to its page", async () => {
        const { dummy, both } = await open({}, "security", "croquet5");
        await both();
        expect(at("panel-frame", manager())).toBeNull();
        expect(words("service-unbacked", manager())).toBe("Not backed by the producers");
        expect(words("service-page", manager())).toBe("Open its page");
        expect(at("service-page", manager())!.getAttribute("href")).toBe("https://guard77.psinet.example/#/croquet5");
        expect(sentences(manager())).toEqual([]);
        // Even a set of hooks that offers a panel for it gets none drawn.
        const watchSlots = dummy.watchSlots;
        dummy.watchSlots = (account, onItem) =>
            watchSlots(account, (item) => {
                if (item.data?.manager.kind === "service") item.data.manager.service.panel = { address: "about:blank#forced", origin: "null" };
                onItem(item);
            });
        document.body.innerHTML = '<main id="page"></main>';
        const page = mount(document.getElementById("page")!, dummy, "security", "croquet5");
        await page.idle();
        expect(at("slot-toggle-manager")!.getAttribute("aria-expanded")).toBe("true");
        expect(document.querySelector("#page iframe")).toBeNull();
        expect(at("service-unbacked", manager())).not.toBeNull();
    });

    it("a service with no panel has the way to its page, and no sentence about it; nothing is a primary action", async () => {
        const { both } = await open({}, "security", "croquet5");
        await both();
        expect(at("panel-frame", owner())).toBeNull();
        expect(words("service-page", owner())).toBe("Open its page");
        expect(words("service-summary", owner())).toBe("12 members, more than half");
        expect(at("service-unbacked", owner())).toBeNull();
        expect(sentences(owner())).toEqual([]);
        expect(primaries()).toEqual([]);
    });
});

describe("the Keys panel (the mock's sample of what the service draws)", () => {
    const body = (slot: "owner" | "manager", account = "alice1", service = "auth-sig") => {
        const made = document.createElement("div");
        made.innerHTML = panelBody(service, account, slot);
        return made;
    };
    /** The sample panel as its page, with its own script running in it. */
    const live = (slot: "owner" | "manager") => {
        document.body.innerHTML = panelBody("auth-sig", "alice1", slot);
        new Function(PANEL_SCRIPT)();
        const key = document.querySelector<HTMLElement>("[data-key]")!;
        const one = (selector: string) => key.querySelector<HTMLElement>(selector)!;
        const option = (id: string) => one(`[role="option"][data-format="${id}"]`);
        const selected = () => [...key.querySelectorAll<HTMLElement>('[role="option"][aria-selected="true"]')].map((made) => made.dataset.format);
        return { key, one, option, selected };
    };

    it("shows only what the network has: keys, recovery and state; no device, no device's name, no day, no adding of passkeys", () => {
        expect([...body("owner").querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["Keys", "Recovery", "State"]);
        expect([...body("manager").querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["Keys", "On this device"]);
        for (const slot of ["owner", "manager"] as const)
            for (const [service, account] of [["auth-sig", "alice1"], ["auth-sig", "teaparty3"], ["auth-multi", "acme24"]]) {
                const panel = body(slot, account, service);
                // What this device alone knows is in its own group, and only there.
                panel.querySelectorAll("[data-local]").forEach((local) => (local.previousElementSibling!.remove(), local.remove()));
                const said = panel.textContent ?? "";
                expect(said, `${service} ${slot}`).not.toMatch(/iphone|macbook|ipad|android|laptop|device|passkeys|add a passkey|added|last used|\bago\b|\b(19|20)\d\d\b/i);
            }
        // The group of this device: what is kept here, with its icon, and no day.
        const local = [...body("manager").querySelectorAll<HTMLElement>("[data-local]")];
        expect(local.map((one) => one.textContent)).toEqual(["Signed in as @alice1"]);
        expect(local[0].querySelector("svg")).not.toBeNull();
        expect(local[0].previousElementSibling!.textContent).toBe("On this device");
        // An account that is not signed in here has no such group.
        expect(body("manager", "teaparty3").querySelector("[data-local]")).toBeNull();
        expect(body("owner").querySelector("[data-local]")).toBeNull();
    });

    it("the keys are a list, Key #1 with its format as the value; the public key is behind the row's Details", () => {
        for (const slot of ["owner", "manager"] as const) {
            const panel = body(slot);
            const keys = [...panel.querySelectorAll<HTMLElement>("[data-key]")];
            expect(keys.length).toBe(1);
            expect(keys[0].querySelector(".row .label")!.textContent).toBe("Key #1");
            expect(keys[0].querySelector(".row .format .value")!.textContent).toBe("k1");
            expect(keys[0].querySelectorAll(".row button").length).toBe(1);
            const details = keys[0].querySelector("details")!;
            expect(details.open).toBe(false);
            expect(details.querySelector(".fingerprint")!.textContent).toMatch(/^[0-9a-f]{4} … [0-9a-f]{4}$/);
            expect(details.querySelector("button")!.textContent).toBe("Copy");
            panel.querySelectorAll("details").forEach((one) => one.remove());
            expect(panel.textContent).not.toMatch(/public key|verify-|fingerprint/i);
        }
    });

    it("offers the formats the network has a verify service for, and no other: each is a service in this repository, the quantum-resistant ones tagged", () => {
        const root = path.resolve(__dirname, "../../../../..");
        for (const format of KEY_FORMATS) {
            // The service is in the repository, and its package names the account the format says verifies it.
            const packages = ["Cargo.toml", "service-rs/Cargo.toml"].map((file) => path.join(root, format.source, file)).filter((file) => fs.existsSync(file));
            expect(packages.some((file) => fs.readFileSync(file, "utf8").includes(`The \`${format.checkerAccount}\` service`)), `${format.source} ${format.checkerAccount}`).toBe(true);
        }
        const options = [...body("owner").querySelectorAll<HTMLElement>('[role="listbox"] [role="option"]')];
        expect(options.map((option) => [option.dataset.format, option.dataset.checkerAccount, option.querySelector("span")!.textContent])).toEqual(KEY_FORMATS.map((format) => [format.id, format.checkerAccount, format.name]));
        expect(options.map((option) => option.querySelector(".tag")?.textContent ?? "")).toEqual(KEY_FORMATS.map((format) => (format.quantum ? QUANTUM_TAG : "")));
        expect(KEY_FORMATS.filter((format) => format.quantum).map((format) => format.name)).toEqual(["ML-DSA", "Falcon"]);
        expect(KEY_FORMATS.map((format) => format.name)).toEqual(expect.arrayContaining(["k1", "r1"]));
    });

    it("takes the checker account of each format the one table has from that table (common-lib verifier.ts: the default for the key's type) and writes none of those itself: where the table names another account the panel offers that one; the two formats no table has keep the account written here", async () => {
        const table = "../../../../user/CommonApi/common/packages/common-lib/src/verifier.ts";
        vi.resetModules();
        vi.doMock(table, () => ({ verifierForKeyType: (type: string) => `verify-new-${type}` }));
        try {
            const fresh = await import("./panels-mock");
            expect(fresh.KEY_FORMATS.map((format) => [format.id, format.checkerAccount])).toEqual([
                ["k1", "verify-new-secp256k1"],
                ["r1", "verify-new-secp256r1"],
                ["p384", "verify-new-secp384r1"],
                ["mldsa", "verify-mld"],
                ["falcon", "verify-fn5"],
            ]);
        } finally {
            vi.doUnmock(table);
            vi.resetModules();
        }
    });

    it("marks the format the key has now, and that one only", () => {
        for (const slot of ["owner", "manager"] as const) {
            const key = body(slot).querySelector<HTMLElement>("[data-key]")!;
            const marked = [...key.querySelectorAll<HTMLElement>('[role="option"][aria-selected="true"]')];
            expect(marked.map((option) => option.dataset.name)).toEqual([key.querySelector(".value")!.textContent]);
            expect(marked[0].querySelector(".check")!.textContent).toBe("✓");
            expect(key.querySelectorAll('[role="option"][aria-selected="false"]').length).toBe(KEY_FORMATS.length - 1);
        }
    });

    it("changing a format: the one control opens the menu, a choice asks once, and only Change format changes the row; a new format is a new public key", () => {
        const { one, option, selected } = live("owner");
        const before = one(".fingerprint").textContent;
        expect([one(".menu").hidden, one(".confirm").hidden]).toEqual([true, true]);
        one(".format").click();
        expect([one(".menu").hidden, one(".confirm").hidden, one(".format").getAttribute("aria-expanded")]).toEqual([false, true, "true"]);
        // The current one changes nothing and asks nothing.
        option("k1").click();
        expect([one(".menu").hidden, one(".confirm").hidden]).toEqual([true, true]);
        one(".format").click();
        option("mldsa").click();
        expect([one(".menu").hidden, one(".confirm").hidden]).toEqual([true, false]);
        expect(one(".confirm p").textContent).toBe("Key #1: k1 → ML-DSA");
        expect(one(".confirm small").textContent).toBe("Asks for your passkey.");
        expect([...one(".confirm").querySelectorAll("button")].map((button) => [button.textContent, button.classList.contains("primary")])).toEqual([["Change format", true], ["Cancel", false]]);
        // Nothing has changed yet; Cancel leaves it so.
        expect([one(".value").textContent, selected()]).toEqual(["k1", ["k1"]]);
        one(".no").click();
        expect([one(".confirm").hidden, one(".value").textContent, selected(), one(".fingerprint").textContent]).toEqual([true, "k1", ["k1"], before]);
        one(".format").click();
        option("mldsa").click();
        one(".go").click();
        expect([one(".confirm").hidden, one(".menu").hidden, one(".value").textContent, selected()]).toEqual([true, true, "ML-DSA", ["mldsa"]]);
        expect(one(".fingerprint").textContent).not.toBe(before);
        // The next change starts from the new one.
        one(".format").click();
        option("r1").click();
        expect(one(".confirm p").textContent).toBe("Key #1: ML-DSA → r1");
    });

    it("a shared account's panel: the people of that side, and how many of them it takes", () => {
        expect([...body("owner", "acme24", "auth-multi").querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["People", "Waiting"]);
        expect([...body("manager", "acme24", "auth-multi").querySelectorAll("h3")].map((h) => h.textContent)).toEqual(["People"]);
        expect(body("owner", "acme24", "auth-multi").querySelector(".badge:not(.good)")!.textContent).toBe("You");
        expect(body("manager", "acme24", "auth-multi").textContent).toContain("Any 1 of 2");
        expect(body("manager", "acme24", "auth-multi").textContent).toContain("@carol5");
    });
});

describe("changing the owner or the manager", () => {
    it("offers the services the producers stand behind and another account; the others only after an explicit step, each marked; no sentence explains or warns here", async () => {
        const { press, both } = await open({}, "security");
        await both();
        await press("slot-change-owner");
        expect(words("flow-title")).toBe("Change the owner of @alice1");
        expect(all("flow-service").map((card) => card.dataset.pick)).toEqual(["auth-sig", "auth-multi", "union-vote"]);
        expect(words("flow-current", at("flow")!.querySelector('[data-pick="auth-sig"]')!)).toBe("Now");
        expect(at("flow-account")!.textContent).toBe("@Another account");
        expect(at("flow-unbacked")).toBeNull();
        expect(at("flow")!.querySelectorAll("p").length).toBe(0);
        expect(primaries()).toEqual(["flow-continue"]);
        await press("flow-show-all");
        expect(all("flow-service").map((card) => card.dataset.pick)).toEqual(["auth-sig", "auth-multi", "union-vote", "guard77", "tinyauth9"]);
        expect(all("flow-unbacked").map((badge) => badge.textContent)).toEqual(["Not backed by the producers", "Not backed by the producers"]);
        expect(at("flow")!.querySelectorAll("p").length).toBe(0);
        // One in no listing says so.
        expect(words("service-publisher", at("flow")!.querySelector('[data-pick="tinyauth9"]')!)).toBe("Not listed in the App Store");
        expect(primaries()).toEqual(["flow-continue"]);
    });

    it("the owner: a confirming step with the one warning, that it cannot be taken back, and who signs; sent on the confirming press only", async () => {
        const { dummy, press, pick, both } = await open({}, "security", "teaparty3");
        await both();
        await press("slot-change-owner");
        await press("flow-continue");
        expect(words("flow-note")).toBe("Choose who or what becomes the owner.");
        await pick("auth-multi");
        await press("flow-continue");
        expect(words("flow-title")).toBe("Make Shared accounts the owner of @teaparty3?");
        expect(words("flow-consequence")).toBe("Shared accounts can do anything with @teaparty3. You cannot take it back.");
        expect(at("flow-consequence")!.className).toBe("warn");
        expect(words("flow-passkey")).toBe("Signed by the owner, with your passkey.");
        expect([...at("flow")!.querySelectorAll("p")].map((one) => one.dataset.testid)).toEqual(["flow-consequence", "flow-passkey"]);
        expect(words("flow-confirm")).toBe("Change owner");
        expect(primaries()).toEqual(["flow-confirm"]);
        expect(dummy.did).toEqual([]);
        await press("flow-confirm");
        expect(dummy.did).toEqual(["change teaparty3 owner auth-multi"]);
        expect(at("flow")).toBeNull();
        expect(words("slots-note")).toBe("Shared accounts is now the owner of @teaparty3.");
        // What was changed is shown, open.
        expect(words("holder-service", owner())).toContain("Shared accounts");
    });

    it("the manager, to another account: the name is put right as it is typed and looked up; one that is no account, the account itself, or the holder now is refused in words", async () => {
        const { dummy, press, pick, type, both } = await open({}, "security", "teaparty3");
        await press("slot-change-manager");
        await pick("@");
        await press("flow-continue");
        expect(words("flow-note")).toBe("Type the account's name.");
        expect((await type("flow-name", " @Nobody_9! ")).value).toBe("nobody-9");
        await press("flow-continue");
        expect(words("flow-note")).toBe("No account is named @nobody-9.");
        await type("flow-name", "teaparty3");
        await press("flow-continue");
        expect(words("flow-note")).toBe("@teaparty3 cannot be its own manager.");
        await type("flow-name", "alice1");
        await press("flow-continue");
        expect(words("flow-note")).toBe("That is the manager now.");
        await type("flow-name", "Carol5");
        await press("flow-continue");
        expect(words("flow-title")).toBe("Make @carol5 the manager of @teaparty3?");
        expect(at("holder-person", at("flow")!)!.textContent).toBe("CCarol Reyes@carol5");
        // The warning is the owner's change's: a manager can be changed again.
        expect(at("flow-consequence")).toBeNull();
        expect([...at("flow")!.querySelectorAll("p")].map((one) => one.textContent)).toEqual(["Signed by the owner, with your passkey."]);
        // Back keeps what was chosen; Cancel sends nothing.
        await press("flow-back");
        expect((at("flow-name") as HTMLInputElement).value).toBe("carol5");
        await press("flow-cancel");
        expect(dummy.did).toEqual([]);
        expect(at("flow")).toBeNull();
        await press("slot-change-manager");
        await pick("@");
        await type("flow-name", "carol5");
        await press("flow-continue");
        await press("flow-confirm");
        expect(dummy.did).toEqual(["change teaparty3 manager @carol5"]);
        expect(words("slots-note")).toBe("@carol5 is now the manager of @teaparty3.");
        await both();
        expect(at("holder-person", manager())!.dataset.account).toBe("carol5");
        expect(at("holder-person", owner())!.dataset.account).toBe("alice1");
    });

    it("where others own the account with you, the change is said to be sent and waiting, and is listed", async () => {
        const { press, pick, type } = await open({}, "security", "acme24");
        await press("slot-change-manager");
        await pick("@");
        await type("flow-name", "erin33");
        await press("flow-continue");
        await press("flow-confirm");
        expect(words("slots-note")).toBe("Sent. It waits for the other owners of @acme24 to approve.");
        expect(at("holder-service", manager())!.dataset.service).toBe("auth-multi");
        expect(at("holder-person", manager())).toBeNull();
        expect(all("waiting-row").map((row) => row.textContent)).toContain("Make @erin33 the manager. Asked by @alice1; 1 of the 2 approvals it needs.");
    });

    it("a change that failed says why on the confirming step, and can be tried again", async () => {
        let fails: string | null = "the network is not answering";
        const { dummy, press, pick, both } = await open({ fails: () => fails }, "security", "teaparty3");
        await both();
        await press("slot-change-owner");
        await pick("auth-sig");
        await press("flow-continue");
        await press("flow-confirm");
        expect(words("flow-note")).toBe("Not changed: the network is not answering");
        expect(words("flow-confirm")).toBe("Try again");
        fails = null;
        await press("flow-confirm");
        expect(dummy.did).toEqual(["change teaparty3 owner auth-sig", "change teaparty3 owner auth-sig"]);
        expect(words("slots-note")).toBe("Keys is now the owner of @teaparty3.");
    });
});

describe("the Services tab", () => {
    it("an account that runs nothing: one sentence, and the App Store is the one thing to do", async () => {
        await open();
        expect(words("services-status")).toBe("@alice1 runs no service.");
        expect(words("services-list")).toBe("List your app in the App Store");
        expect(at("services-list")!.getAttribute("href")).toBe("https://appstore.psinet.example/publish/alice1");
        expect(primaries()).toEqual(["services-list"]);
        expect(at("listing")).toBeNull();
    });

    it("an account that runs a service: its App Store listing with the whole package, this account marked; managing is in the App Store", async () => {
        await open({}, "services", "acme24");
        const { services } = sampleWorld().acme24;
        if (!services.known || !services.runs || !services.listing) throw new Error("the sample has no listing");
        expect(words("services-status")).toBe(`@acme24 runs a service, since ${day(services.since!)}.`);
        expect(words("listing-name")).toBe("Acme Shop");
        expect(words("listing-publisher")).toBe("By @acme24");
        expect(words("listing-version")).toBe("Version 1.4.2 installed");
        expect(words("listing-words")).toBe(services.listing.words);
        expect(all("listing-row").map((row) => [row.dataset.account, !!at("listing-this", row)])).toEqual([
            ["acme24", true],
            ["acme-pay2", false],
            ["acme-track3", false],
        ]);
        expect(words("services-manage")).toBe("Manage in the App Store");
        expect(at("services-manage")!.getAttribute("href")).toBe(services.listing.manage);
        expect(primaries()).toEqual(["services-manage"]);
    });

    it("a service in no listing is said to be so, with the way to list it", async () => {
        await open({}, "services", "teaparty3");
        expect(words("services-status")).toContain("@teaparty3 runs a service, since ");
        expect(words("services-unlisted")).toContain("Not listed in the App Store");
        expect(words("services-list")).toBe("List it in the App Store");
        expect(primaries()).toEqual(["services-list"]);
        expect(at("listing")).toBeNull();
    });

    it("has no replacing of a program in any state: no file is asked for, nothing says Replace", async () => {
        for (const account of ["alice1", "acme24", "teaparty3"]) {
            document.body.innerHTML = '<main id="page"></main>';
            await open({}, "services", account);
            expect(document.getElementById("page")!.textContent, account).not.toMatch(/replace|choose a file|program/i);
            expect(document.querySelector('#page input[type="file"]'), account).toBeNull();
        }
    });
});

describe("the live page", () => {
    it("shows only what the accounts plugin can say today: the account, and where a service's program is replaced; no Security tab, no listing, nothing empty or promised", async () => {
        const { hooks: live } = await import("./hooks-live");
        window.history.replaceState(null, "", "#security");
        const page = mount(document.getElementById("page")!, live, "security");
        await page.idle();
        expect([...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent)).toEqual(["Profile", "Services"]);
        // The address named a tab that is not there: the first one is shown.
        expect(at("tab-profile")!.getAttribute("aria-selected")).toBe("true");
        expect(words("profile-name")).toBe("@alice1");
        expect(words("profile-access")).toBe("Signed in");
        for (const absent of ["profile-display-name", "profile-bio", "about-edit", "profile-created", "profile-invited", "profile-kind", "related", "slot-owner", "slot-manager", "waiting", "panel-frame"]) expect(at(absent)).toBeNull();
        expect(document.querySelector("#page a")).toBeNull();
        expect(document.querySelector("#page button:disabled")).toBeNull();
        expect(outsideDetails()).not.toMatch(/soon|to come|not yet|today/i);
        at("tab-services")!.click();
        await page.idle();
        expect(words("services-elsewhere")).toBe("Replacing the program is done from the terminal for now.");
        expect(ELSEWHERE).toBe("Replacing the program is done from the terminal for now.");
        for (const absent of ["services-status", "listing", "services-list", "services-manage", "services-unlisted"]) expect(at(absent)).toBeNull();
        expect(primaries()).toEqual([]);
        expect(document.querySelector("#page a")).toBeNull();
        expect(document.querySelector("#page iframe")).toBeNull();
        // What the person decided is the plugin's two live queries, and nothing is shown of either before it answers.
        expect(at("trusted-empty")).toBeNull();
        expect(all("trusted-row")).toEqual([]);
        liveQuery("trusted").onItem({ block: 0, pending: false, followed: true, answer: fixture("trusted.one.answer") });
        await page.idle();
        expect(all("trusted-row").map((row) => row.dataset.app)).toEqual(["workshop"]);
        expect(at("not-live")).toBeNull();
        liveQuery("requests").onItem({ block: 0, pending: false, followed: true, answer: fixture("requests.two.answer") });
        await page.idle();
        expect(words("request-question")).toBe("Allow appstore to replace the program of alice?");
        expect(words("request-more")).toBe("1 more request waits after this one.");
        // Allow is a call of the plugin, and the page keeps the question until the query says it is gone.
        at("request-allow")!.click();
        await page.idle();
        expect(inHome.called).toEqual(['answer_request {"id":"r1","allow":true,"always":false}']);
        expect(words("request-question")).toBe("Allow appstore to replace the program of alice?");
        liveQuery("requests").onItem({ block: 0, pending: false, followed: true, answer: fixture("requests.none.answer") });
        await page.idle();
        expect(at("request")).toBeNull();
        page.stop();
        expect(inHome.opened.filter((one) => !one.stopped)).toEqual([]);
    });
});

/** Every screen of the mock: each sample account on each tab, and each step of a change. */
const SCREENS = (["alice1", "acme24", "croquet5", "teaparty3", "bob42"] as const).flatMap((account) => (["profile", "security", "services"] as const).map((tab) => [account, tab] as const));
/** The way out of Accounts that a link may be: an auth service's own page, or the App Store. */
const WAYS_OUT = ["service-page", "services-list", "services-manage"];

/** The sentences that explained the page or the model: none is to come back, on any screen. */
const EXPLAINING =
    /managed by|comes from|not from accounts|has the last word|acts for|the same as|only the owner of|so it is not shown|nothing to show|nothing to set up|set up on its own page|you cannot undo|take care|is set up for|nothing changes until|a person, or an account|have not checked these|a service makes an account|an account that runs a service is|it is part of this app|people cannot see|versions, upgrades|without asking you|approved where the owners/i;

describe("every screen", () => {
    it("has at most one primary action, and no word of what things are made of outside Details", async () => {
        const check = (name: string) => {
            expect(primaries().length, name).toBeLessThanOrEqual(1);
            expect(outsideDetails(), name).not.toMatch(/wasm|webassembly|plugin|hash|transaction|auth-sig|auth-multi|auth service|pssz|threshold|multi-?sig|sha-?256|iframe|\bslot\b/i);
            expect(outsideDetails(), name).not.toMatch(/day to day|\bcontrol\b|authority|\bdebt|\bowe/i);
            // No sentence explains the interface or the model.
            expect(outsideDetails(), name).not.toMatch(EXPLAINING);
        };
        for (const [account, tab] of SCREENS) {
            document.body.innerHTML = '<main id="page"></main>';
            const { press, pick, both } = await open({}, tab, account);
            await both();
            expect(at(`tab-${tab}`)!.getAttribute("aria-selected"), `${account} ${tab}`).toBe("true");
            check(`${account} ${tab}`);
            if (tab !== "security" || !at("slot-change-owner")) continue;
            await press("slot-change-owner");
            await press("flow-show-all");
            check(`${account} choosing`);
            await pick("union-vote");
            await press("flow-continue");
            check(`${account} confirming`);
        }
    });

    it("leads out of the page only by a way that says where: an auth service's own page, or the App Store", async () => {
        for (const [account, tab] of SCREENS) {
            document.body.innerHTML = '<main id="page"></main>';
            const { both } = await open({}, tab, account);
            await both();
            const links = [...document.querySelectorAll<HTMLElement>("#page a")];
            expect(links.map((link) => link.dataset.testid).filter((testid) => !WAYS_OUT.includes(testid!)), `${account} ${tab}`).toEqual([]);
            for (const link of links) expect(link.textContent || link.getAttribute("aria-label"), `${account} ${tab}`).toMatch(/page|App Store/);
            expect(outsideDetails(), `${account} ${tab}`).not.toMatch(/More to come|coming soon/i);
        }
    });
});

describe("the build status (the mock's, for the builder)", () => {
    const HOOKS_EXTRA = ["did", "watched", "open", "say", "fail", "appAsks", "appPublishes", "appTakesDown", "present", "signIn"];
    /** Every item the page names, over every screen and state the mock can show. */
    const drawn = async () => {
        const ids = new Set<string>();
        const collect = () => document.querySelectorAll<HTMLElement>("[data-spec]").forEach((item) => ids.add(item.dataset.spec!));
        const fresh = () => void (document.body.innerHTML = '<main id="page"></main>');
        for (const [account, tab] of SCREENS) {
            fresh();
            const { press, pick, both } = await open({}, tab, account);
            collect();
            await both();
            collect();
            if (tab !== "security" || !at("slot-change-owner")) continue;
            await press("slot-change-owner");
            await press("flow-show-all");
            collect();
            await pick("auth-multi");
            await press("flow-continue");
            collect();
        }
        fresh();
        await open({ requests: [request("r1", "appstore", "alice1")] });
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

    it("every item the page draws has a row, and every row is an item the mock draws or a requirement of one: nothing is pruned from either", async () => {
        const items = await drawn();
        expect(items).toEqual(SPEC.filter((row) => !row.under).map((row) => row.id).sort());
        expect(new Set(SPEC.map((row) => row.id)).size).toBe(SPEC.length);
        for (const row of SPEC.filter((one) => one.under)) expect(items, row.id).toContain(row.under);
        // The embedded panel's requirements are all there, and the replacing that moves to the App Store.
        expect(under("slot.panel").map((row) => row.id)).toEqual(["panel.address", "panel.framing", "panel.node", "panel.depth", "panel.backed", "panel.identity", "panel.prompts", "panel.height", "panel.terminal", "keys.list", "keys.format", "keys.format.k1", "keys.format.r1", "keys.format.p384", "keys.format.mldsa", "keys.format.falcon", "keys.format.change", "keys.public", "keys.recovery", "keys.state", "keys.device", "shared.people"]);
        // A format the panel offers is a row, and a row is a format it offers.
        expect(SPEC.filter((row) => row.id.startsWith("keys.format.") && row.id !== "keys.format.change").map((row) => row.id)).toEqual(KEY_FORMATS.map((format) => `keys.format.${format.id}`));
        expect(under("services.manage").map((row) => row.id)).toEqual(["services.replace"]);
        expect(specOf("services.replace")!.item).toContain("MOVES TO THE APP STORE");
    });

    it("no row and no screen name keeps the names that were dropped", () => {
        for (const row of SPEC) {
            expect(["Page", "Profile", "Security", "Services"], row.id).toContain(row.screen);
            expect(`${row.id} ${row.item} ${row.where}`, row.id).not.toMatch(/day to day|authority|program tab|"Control"|hand over control/i);
        }
    });

    it("a row says what it needs: nothing for what works today, where and what for the rest; each with evidence", () => {
        for (const row of SPEC) {
            expect(row.evidence.length, row.id).toBeGreaterThan(0);
            expect(!!row.where, row.id).toBe(row.class !== "a");
            expect(!!row.needs, row.id).toBe(row.class !== "a");
            // Evidence names things, never a line: neither "file:12" nor "12-14".
            for (const cite of row.evidence) expect(citeWords(cite), row.id).not.toMatch(/:\d|\d-\d/);
        }
        // An entry written out: the file, its names in code type, what they show in brackets; the file alone; a sentence that cites none.
        expect(
            [
                { file: "a/b.rs", names: ["fn one", "TWO"], says: "what they show" },
                { file: "a/b.rs", names: [], says: "nothing of it reads x" },
                { file: "a/b.rs", names: ["fn one"], says: "" },
                { file: "a/b.rs", names: [], says: "" },
                { file: "", names: [], says: "A sentence of its own." },
            ].map(citeWords),
        ).toEqual(["a/b.rs `fn one`, `TWO` (what they show)", "a/b.rs (nothing of it reads x)", "a/b.rs `fn one`", "a/b.rs", "A sentence of its own."]);
        expect([markWords(specOf("services.trusted")!), markWords(specOf("slot.panel")!), markWords(specOf("profile.about")!), markWords(specOf("owner.card")!)]).toEqual([
            "works today",
            "needs host support: a page inside an app's frame is not answered by Home",
            "needs accounts (asking profiles)",
            "needs chain support: an owner slot and a manager slot on the account",
        ]);
    });

    it("Build status puts one marker on every item, once, lists an item's requirements with it, and off the page is as it was", async () => {
        const { press } = await open({}, "security");
        const page = document.getElementById("page")!;
        const before = page.textContent;
        expect(document.querySelector("[data-spec-mark]")).toBeNull();
        const stop = markAlways(page);
        const marks = () => [...page.querySelectorAll<HTMLElement>("[data-spec-mark]")].map((made) => made.dataset.specMark).sort();
        const items = () => [...page.querySelectorAll<HTMLElement>("[data-spec]")].map((item) => item.dataset.spec).sort();
        expect(marks()).toEqual(items());
        mark(page);
        expect(marks()).toEqual(items());
        expect(page.querySelector('[data-spec-mark="owner.card"]')!.textContent).toBe("needs chain support: an owner slot and a manager slot on the account");
        expect(page.querySelector('[data-spec-mark="slot.service"]')!.textContent).toBe("needs accounts (asking appstore)");
        // What the panel needs is listed with it, once, each with its own status.
        expect([...page.querySelectorAll<HTMLElement>("[data-spec-need]")].map((need) => need.dataset.specNeed)).toEqual(under("slot.panel").map((row) => row.id));
        expect(page.querySelector('[data-spec-need="panel.identity"]')!.className).toBe("spec-mark spec-h");
        // A marker's tip has the item's evidence, each entry as it is written out.
        expect(page.querySelector<HTMLElement>('[data-spec-mark="owner.card"]')!.title.split("\n")).toContain("packages/system/Accounts/include/services/system/Accounts.hpp `setAuthServ` (the account sets its own one auth service)");
        expect(page.querySelector<HTMLElement>('[data-spec-need="panel.identity"]')!.title.split("\n")).toContain("packages/user/Supervisor/ui/src/host/origin.ts `underDock`, `above.length === 2` (exactly two ancestors)");
        // A control keeps its own words: its marker is beside it, not in it.
        expect(words("slot-change-manager")).toBe("Change");
        // The page draws again: the new items are marked too.
        await press("tab-services");
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(marks()).toEqual(items());
        expect(page.querySelector('[data-spec-mark="services.trusted"]')!.textContent).toBe("works today");
        await press("tab-security");
        stop();
        expect(document.querySelector("[data-spec-mark], [data-spec-needs]")).toBeNull();
        expect(page.textContent).toBe(before);
    });

    it("What to build lists every row once, the chain's first, then the apps', then the host's, then what works, each naming the item it unblocks", () => {
        const view = buildView(document);
        const groups = [...view.querySelectorAll<HTMLElement>('[data-testid="build-group"]')];
        const kinds = groups.map((group) => group.dataset.kind);
        expect([...new Set(kinds)]).toEqual(["Chain service change", "App change (a plugin call, a page or a site setting)", "Host support", "Page only (works today)"]);
        const rows = [...view.querySelectorAll<HTMLElement>('[data-testid="build-row"]')];
        expect(rows.map((row) => row.dataset.id).sort()).toEqual(SPEC.map((row) => row.id).sort());
        for (const group of groups)
            for (const row of group.querySelectorAll<HTMLElement>('[data-testid="build-row"]')) {
                const spec = specOf(row.dataset.id!)!;
                expect({ a: "Page only (works today)", b: "App change (a plugin call, a page or a site setting)", c: "Chain service change", h: "Host support" }[spec.class], spec.id).toBe(group.dataset.kind);
                expect(row.querySelector(".build-item")!.textContent).toBe(`${spec.screen}: ${spec.item}`);
                // The row ends with its evidence, written out.
                expect([...row.querySelectorAll("small")].at(-1)!.textContent, spec.id).toBe(spec.evidence.map(citeWords).join("; "));
            }
        // One thing to build may unblock several items: they are together.
        const slots = groups.find((group) => group.querySelector("h3")!.textContent === "An owner slot and a manager slot on the account")!;
        expect([...slots.querySelectorAll<HTMLElement>('[data-testid="build-row"]')].map((row) => row.dataset.id)).toEqual(expect.arrayContaining(["owner.card", "manager.card", "slot.change"]));
    });

    it("SPEC.md is the table, written out: the two do not differ", () => {
        expect(fs.readFileSync(path.resolve(__dirname, "../SPEC.md"), "utf8")).toBe(specMarkdown());
        expect(specMarkdown()).toContain("(`services.replace`, requirement of `services.manage`) | h: needs host support: a file chooser for an app's page; and the App Store has no upgrade |");
        expect(specMarkdown()).toContain("| Services | Apps you always trust, each with Remove (`services.trusted`) | a: works today |");
    });

    it("the live page draws only items that work today", async () => {
        const { hooks: live } = await import("./hooks-live");
        const page = mount(document.getElementById("page")!, live, "profile");
        await page.idle();
        const classes = () => [...document.querySelectorAll<HTMLElement>("[data-spec]")].map((item) => [item.dataset.spec, specOf(item.dataset.spec!)?.class]);
        expect(classes().length).toBeGreaterThan(1);
        expect(classes().filter(([, status]) => status !== "a")).toEqual([]);
        at("tab-services")!.click();
        await page.idle();
        expect(classes().map(([id]) => id)).toEqual(["page.session", "services.trusted"]);
        page.stop();
    });
});

describe("the words", () => {
    it("sizes and fingerprints are written for a person", () => {
        expect([sizeWords(1), sizeWords(512), sizeWords(48_211), sizeWords(2_516_582)]).toEqual(["1 byte", "512 bytes", "47.1 KB", "2.4 MB"]);
        expect(fingerprintWords("93a44bbb96c7")).toBe("93a4 4bbb 96c7");
    });

    it("a name is put right as it is typed", () => {
        expect([cleanName("Alice1"), cleanName(" @Bob_Smith42 "), cleanName("d.a.v.e!22"), cleanName("42-Acme 7"), cleanName("a".repeat(30))]).toEqual(["alice1", "bob-smith42", "dave22", "acme7", "a".repeat(24)]);
    });

    it("the sample names are names a person can have for nothing: four letters or more, with a digit", () => {
        for (const name of Object.keys(sampleWorld())) expect(name, name).toMatch(/^(?=.*\d)[a-z][a-z0-9-]{3,}$/);
    });

    it("the dummy says what the plugin says: its question and its box are the plugin's own text", () => {
        const api = fs.readFileSync(path.resolve(__dirname, "../../client-plugin/api/src/lib.rs"), "utf8");
        // The fixed words of each, as the Rust source has them (its `{}` are the names).
        expect(api).toContain('format!("Allow {app} to replace the program of {account}?")');
        expect(question("{app}", "{account}")).toBe("Allow {app} to replace the program of {account}?");
        expect(api).toContain('format!("Always trust {app} for this")');
        expect(always("{app}")).toBe("Always trust {app} for this");
    });
});

describe("the page in Home: an app is used in Home, never at its own address", () => {
    beforeEach(() => {
        document.body.innerHTML = '<main id="page"></main>';
        Object.assign(inHome, { leaving: false, framed: false, asked: [], route: undefined });
    });

    it("INSIDE HOME THE PAGE STARTS NO SIGN-IN OF ITS OWN: nobody signed in, its one action asks Home, and no link leads to a sign-in page", async () => {
        const { dummy, press } = await open({ user: "", insideHome: true });
        expect(primaries()).toEqual(["sign-in"]);
        expect(at("sign-in")!.tagName).toBe("BUTTON");
        expect(at("sign-in")!.textContent).toBe("Sign in");
        expect(document.querySelector("#page a")).toBeNull();
        expect(dummy.did).toEqual([]);
        await press("sign-in");
        expect(dummy.did).toEqual(["ask Home to sign in"]);
    });
    it("not inside Home (the mock, a page with no network above it): the sign-in page's own link, and Home is asked nothing", async () => {
        const { dummy } = await open({ user: "" });
        expect(at("sign-in")!.tagName).toBe("A");
        expect(at("sign-in")!.getAttribute("href")).toBe("#sign-in");
        expect(dummy.did).toEqual([]);
    });

    it("THE LIVE HOOKS: inside Home is the dock's word, the sign-in is a round asked of Home, and Home's place is heard", async () => {
        const { hooks: live } = await import("./hooks-live");
        expect(live.home.addressing).toBe("path");
        expect(live.home.inside()).toBe(false);
        inHome.framed = true;
        expect(live.home.inside()).toBe(true);
        live.home.askSignIn();
        expect(inHome.asked).toEqual(["round sign-in"]);
        const heard: string[] = [];
        live.home.onPlace((path) => heard.push(path));
        inHome.route!("/acme24/security");
        expect(heard).toEqual(["/acme24/security"]);
    });

    it("THE ADDRESS NAMES THE ACCOUNT AND THE TAB BY ITS PATH (`/@accounts/<account>/<tab>` of Home's address)", () => {
        const path = (pathname: string) => placeNamed({ pathname, hash: "#services" }, "path");
        expect(path("/alice1/security")).toEqual({ account: "alice1", tab: "security" });
        expect(path("/alice1/services/")).toEqual({ account: "alice1", tab: "services" });
        expect(path("/alice1")).toEqual({ account: "alice1", tab: "profile" });
        expect(path("/alice1/nosuchtab")).toEqual({ account: "alice1", tab: "profile" });
        // (The signed-in account's own: a tab alone, or nothing.)
        expect(path("/security")).toEqual({ account: "", tab: "security" });
        expect(path("/")).toEqual({ account: "", tab: "profile" });
        // (A name is put right as a typed one is: nothing else of an address becomes an account.)
        expect(path("/Alice1/profile").account).toBe(cleanName("Alice1"));
        expect(placeOfPath("/acme24/security?x=1#y")).toEqual({ account: "acme24", tab: "security" });
        expect(placeAddress("path", { account: "alice1", own: true, tab: "security" })).toBe("/alice1/security");
        expect(placeAddress("path", { account: "acme24", own: false, tab: "profile" })).toBe("/acme24/profile");
        expect(placeAddress("path", { account: "", own: true, tab: "profile" })).toBe("/profile");
        expect(placeEvent("path")).toBe("popstate");
    });
    it("the mock, one file from disk, names them after `#`, the signed-in account left out", () => {
        expect(placeNamed({ pathname: "/some/folder/index.html", hash: "#acme24/security" }, "fragment")).toEqual({ account: "acme24", tab: "security" });
        expect(placeNamed({ pathname: "/x", hash: "#services" }, "fragment")).toEqual({ account: "", tab: "services" });
        expect(placeNamed({ pathname: "/x", hash: "" }, "fragment")).toEqual({ account: "", tab: "profile" });
        expect(placeAddress("fragment", { account: "alice1", own: true, tab: "security" })).toBe("#security");
        expect(placeAddress("fragment", { account: "acme24", own: false, tab: "profile" })).toBe("#acme24/profile");
        expect(placeEvent("fragment")).toBe("hashchange");
    });
    it("the page writes its own place by the address it was given to write: a tab pressed, another account shown", async () => {
        window.history.replaceState(null, "", "/");
        const dummy = makeDummy();
        const page = mount(document.getElementById("page")!, dummy, "profile", "", (place) => placeAddress("path", place));
        await page.idle();
        at("tab-services")!.click();
        await page.idle();
        expect(`${window.location.pathname}${window.location.hash}`).toBe("/alice1/services");
        page.show("teaparty3", "security");
        await page.idle();
        expect(`${window.location.pathname}${window.location.hash}`).toBe("/teaparty3/security");
        expect(words("profile-name") ?? words("path")).toContain("teaparty3");
        page.stop();
        window.history.replaceState(null, "", "/");
    });

    // The page's entry (main.ts), read as text: what runs as the file is loaded.
    const main = fs.readFileSync(path.resolve(__dirname, "main.ts"), "utf8");
    const atLoad = main.split("\n").filter((line) => /^\S/.test(line) && !/^(import |\/\/|\}|\);)/.test(line));
    it("AT ITS OWN ADDRESS NOTHING OF THE PAGE RUNS: the one statement at load asks whether the tab is leaving for Home", () => {
        expect(atLoad).toEqual(["const start = () => {", "if (!hooks.home.leaving()) start();"]);
        expect(main).not.toMatch(/common-lib|signIn|location\.(assign|replace|href\s*=)/);
    });
    it("the live hooks ask the node's library that once, before the plugin is made, and hand the tab over by it", async () => {
        const { hooks: live } = await import("./hooks-live");
        // (Nothing is connected as the files are read: the plugin is made when first asked for.)
        const plugin_ = fs.readFileSync(path.resolve(__dirname, "plugin-live.ts"), "utf8");
        expect(plugin_).toContain("export const plugin = () => (made ??= clientPlugin<Methods, Record<string, never>>());");
        for (const file of ["plugin-live.ts", "hooks-live.ts"]) expect(fs.readFileSync(path.resolve(__dirname, file), "utf8")).not.toMatch(/^(export )?const \w+ = clientPlugin</m);
        inHome.leaving = true;
        expect(live.home.leaving()).toBe(true);
    });
});
