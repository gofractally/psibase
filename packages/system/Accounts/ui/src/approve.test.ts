// Accounts' approval page (approve.html) with the dummy hooks, pressed as a person presses it: the ONE request
// whose id is in the address, in each state of the layout (gofractally/psibase#3419, its sections 1 to 4).
//
// Each test names what it holds; each was seen to fail from a fault planted in approve.ts, request-sheet.ts or
// hooks-dummy.ts (listed in the commit that added it).
import { beforeEach, describe, expect, it } from "vitest";

import { mountApprove } from "./approve";
import type { Asking, AskingPages } from "./hooks";
import { type Dummy, type DummyOptions, always, makeDummy, noPagesNote, noPagesQuestion, pagesAlways, pagesNote, pagesQuestion, question } from "./hooks-dummy";

const at = (testid: string, within: ParentNode = document) => within.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const words = (testid: string, within: ParentNode = document) => at(testid, within)?.textContent ?? null;
/** The buttons and links that are the primary action of what is shown. */
const primaries = () => [...document.querySelectorAll<HTMLElement>(".primary")].map((b) => b.dataset.testid);
/** What a card that is not the question says: its title, its words, its one way on (null: there is none). */
const card = () => [words("approve-title"), words("approve-words"), words("approve-way")];
/** What Details lists: each name with its value. */
const rows = () => [...at("details")!.querySelectorAll("dt")].map((name) => [name.textContent, name.nextElementSibling!.textContent]);

const ASKED = 1_780_000_000;
/** When a request was asked, as the sheet says it: the day and the time. */
const moment = (seconds: number) => new Date(seconds * 1000).toLocaleString(undefined, { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
/** A folder's id, as the plugin's row carries it (the page shows the text it is handed). */
const FOLDER_ID = "bafybeiarceirceirceirceirceirceirceirceirceirceirceirceirce";
/** The three requests the plugin has, in its own words. */
const publish = (id: string, app: string, account: string): AskingPages => ({ id, app, account, question: pagesQuestion(app, account), note: pagesNote(account), always: pagesAlways(app, account), folderId: FOLDER_ID, askedAt: ASKED });
const takeDown = (id: string, app: string, account: string): AskingPages => ({ id, app, account, question: noPagesQuestion(app, account), note: noPagesNote(account), always: "", folderId: "", askedAt: ASKED });
const program = (id: string, app: string, account: string): Asking => ({ id, app, account, codeHash: "ab".repeat(32), size: 2048, question: question(app, account), always: always(app), askedAt: ASKED });

/** The address Home's window and the supervisor's hop both make: the request's id, and who it was made as. */
const HERE = "?request=p1&user=alice";
const NOTHING_WAITS = ["Nothing is waiting here", "This was answered already, or it waited too long. Go back to the app and try again."];
/** A page of its own: the top of its tab (where an app at its own address sent it). */
const OWN = { insideHome: false };

/**
 * The page at rest. Unless a test says otherwise: alice is signed in, shop asked to publish her pages (request p1),
 * and the page is in Home's window. `before`: what the test does to the dummy before the page is there.
 */
const open = async (options: DummyOptions = {}, search = HERE, before?: (dummy: Dummy) => void) => {
    const dummy = makeDummy({ user: "alice", pageRequests: [publish("p1", "shop", "alice")], insideHome: true, ...options });
    before?.(dummy);
    const page = mountApprove(document.getElementById("page")!, dummy, search);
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

/**
 * THE ANSWER IS HELD WHERE THE PLUGIN'S IS: its row is written and the watch has said so, and the call itself is not
 * answered yet (the plugin says `dismiss` after its write). `there`: that moment is reached; `release`: the call is answered.
 */
const held = (dummy: Dummy) => {
    const real = dummy.answerRequest;
    let arrived = () => {};
    let release = () => {};
    const there = new Promise<void>((resolve) => (arrived = resolve));
    const gate = new Promise<void>((resolve) => (release = resolve));
    dummy.answerRequest = async (...args) => {
        await real(...args);
        arrived();
        await gate;
    };
    return { there, release: () => release() };
};

beforeEach(() => {
    document.body.innerHTML = '<main id="page"></main>';
});

describe("1. the question, in Home's window", () => {
    it("the question, the line under it and the box are the plugin's words; the box is not ticked; Allow is the one primary action", async () => {
        await open();
        expect([words("request-question"), words("request-does"), at("request-always")!.parentElement!.textContent, (at("request-always") as HTMLInputElement).checked, words("request-allow"), words("request-decline"), primaries()]).toEqual([
            "Allow shop to publish the pages of alice?",
            "Everyone who opens alice gets these pages.",
            "Always trust shop to publish the pages of alice",
            false,
            "Allow",
            "Don't allow",
            ["request-allow"],
        ]);
    });

    it("it is the one thing on the page: no tabs, no path, no count of other requests, no card beside it", async () => {
        // (Another request waits too: the page is of ONE id.)
        await open({ requests: [program("r1", "shop", "alice")] });
        expect([document.querySelectorAll("#page > *").length, document.querySelector('[role="tab"]'), at("path"), at("request-more"), at("approve-title")]).toEqual([1, null, null, null, null]);
    });

    it("when it was asked (the day and the time) and the folder's id are in Details, closed at first", async () => {
        await open();
        expect([(at("details") as HTMLDetailsElement).open, rows()]).toEqual([
            false,
            [
                ["Asked", moment(ASKED)],
                ["Folder id", FOLDER_ID],
            ],
        ]);
    });

    it("Allow, this once: one answer, and nothing is remembered", async () => {
        const { dummy, press } = await open();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer p1 allow"]);
    });

    it("Allow with the box ticked: the answer says always", async () => {
        const { dummy, press } = await open();
        at("request-always")!.click();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer p1 allow always"]);
    });

    it("Don't allow with the box ticked is a refusal, and nothing is remembered", async () => {
        const { dummy, press } = await open();
        at("request-always")!.click();
        await press("request-decline");
        expect(dummy.did).toEqual(["answer p1 refuse"]);
    });

    it("while the answer is on its way the buttons and the box take no press, and a second press asks nothing", async () => {
        const { dummy, page } = await open();
        const { there, release } = held(dummy);
        at("request-allow")!.click();
        await there;
        const taken = ["request-allow", "request-decline", "request-always"].map((name) => (at(name) as HTMLButtonElement).disabled);
        at("request-decline")!.click();
        at("request-allow")!.click();
        release();
        await page.idle();
        expect([taken, dummy.did]).toEqual([[true, true, true], ["answer p1 allow"]]);
    });

    it("the watch says the request is gone while the answer is on its way: the question stays as it is, and nothing says that nothing waits", async () => {
        const { dummy, page } = await open();
        const { there, release } = held(dummy);
        at("request-allow")!.click();
        await there;
        const meanwhile = [words("request-question"), at("approve-title")];
        release();
        await page.idle();
        expect(meanwhile).toEqual(["Allow shop to publish the pages of alice?", null]);
    });

    it("the answer taken: the page says Allowed, the question is gone, and in Home's window there is no way on", async () => {
        const { press } = await open();
        await press("request-allow");
        expect([card(), at("request"), primaries()]).toEqual([["Allowed", null, null], null, []]);
    });

    it("Don't allow, taken: the page says Not allowed", async () => {
        const { press } = await open();
        await press("request-decline");
        expect([card(), at("request")]).toEqual([["Not allowed", null, null], null]);
    });
});

describe("2. the two other requests the plugin has, in the same sheet", () => {
    it("taking pages down: the plugin's question and line, no box to remember it by, and no folder", async () => {
        await open({ pageRequests: [takeDown("p1", "shop", "alice")] });
        expect([words("request-question"), words("request-does"), at("request-always"), rows()]).toEqual(["Allow shop to take down the pages of alice?", "alice will have no pages.", null, [["Asked", moment(ASKED)]]]);
    });

    it("taking pages down, allowed: the answer never says always", async () => {
        const { dummy, press } = await open({ pageRequests: [takeDown("p1", "shop", "alice")] });
        await press("request-allow");
        expect(dummy.did).toEqual(["answer p1 allow"]);
    });

    it("a request about a program: the plugin's question and box, no line under it, and the size stated and the code's hash in Details", async () => {
        await open({ pageRequests: [], requests: [program("r1", "shop", "alice")] }, "?request=r1&user=alice");
        expect([words("request-question"), at("request-does"), at("request-always")!.parentElement!.textContent, rows()]).toEqual([
            "Allow shop to replace the program of alice?",
            null,
            "Always trust shop for this",
            [
                ["Asked", moment(ASKED)],
                ["Size stated for the code", "2.0 KB (2048 bytes)"],
                ["Code hash (SHA-256 of the stored code)", Array(16).fill("abab").join(" ")],
            ],
        ]);
    });

    it("a request about a program is answered by its own id", async () => {
        const { dummy, press } = await open({ requests: [program("r1", "shop", "alice")] }, "?request=r1&user=alice");
        at("request-always")!.click();
        await press("request-allow");
        expect(dummy.did).toEqual(["answer r1 allow always"]);
    });
});

describe("3. everything else: a title, a few words, at most one way on", () => {
    it("before the plugin answered: One moment, and no way on", async () => {
        await open(OWN, HERE, (dummy) => dummy.say({ silent: true }));
        expect([card(), at("request")]).toEqual([["One moment", "Reading what was asked.", null], null]);
    });

    it("while the plugin is still starting: One moment, and the plugin is asked nothing yet", async () => {
        const { dummy } = await open(OWN, HERE, (made) => {
            const starting = { ready: false, user: "", notice: "" };
            made.session = () => starting;
            made.onSession = (handler) => {
                handler(starting);
                return () => {};
            };
        });
        expect([card(), dummy.watched]).toEqual([["One moment", "Reading what was asked.", null], []]);
    });

    it("no request waits under the id: Nothing is waiting here; on a page of its own the one way on is Accounts' first page", async () => {
        await open(OWN, "?request=zz&user=alice");
        expect([card(), at("approve-way")!.tagName, at("approve-way")!.getAttribute("href"), primaries(), at("request")]).toEqual([[...NOTHING_WAITS, "Open Accounts"], "A", "/", ["approve-way"], null]);
    });

    it("no request waits under the id, in Home's window: the same words and no way on", async () => {
        await open({}, "?request=zz&user=alice");
        expect(card()).toEqual([...NOTHING_WAITS, null]);
    });

    it("an address with no id of a request says the same, and the plugin is not asked", async () => {
        for (const search of ["", "?user=alice", "?request=&user=alice", "?request=a%20b&user=alice", `?request=${"a".repeat(65)}&user=alice`]) {
            document.body.innerHTML = '<main id="page"></main>';
            const { dummy } = await open({}, search);
            expect([search, card(), dummy.watched]).toEqual([search, [...NOTHING_WAITS, null], []]);
        }
    });

    it("the request is answered elsewhere while the question is up: Nothing is waiting here", async () => {
        const { dummy, page } = await open();
        await dummy.answerRequest("p1", false, false);
        await page.idle();
        expect([card(), at("request")]).toEqual([[...NOTHING_WAITS, null], null]);
    });

    it("nobody is signed in: Sign in to answer this, no words, nothing of the request, and the plugin is not asked", async () => {
        const { dummy } = await open({ ...OWN, user: "" });
        expect([card(), at("request"), dummy.watched, primaries()]).toEqual([["Sign in to answer this", null, "Sign in"], null, [], ["approve-way"]]);
    });

    it("nobody is signed in, on a page of its own: the press asks for a sign-in, and nothing else", async () => {
        const { dummy, press } = await open({ ...OWN, user: "" });
        await press("approve-way");
        expect(dummy.did).toEqual(["sign in"]);
    });

    it("nobody is signed in, in Home's window: no way on", async () => {
        await open({ user: "" });
        expect(card()).toEqual(["Sign in to answer this", null, null]);
    });

    it("signed in as another account than the address names: said so, with who Accounts is open as; nothing of the request is read or shown", async () => {
        // (The dummy WOULD answer bob with the request: the page does not ask.)
        const { dummy } = await open({ ...OWN, user: "bob", pageRequests: [publish("p1", "shop", "alice")] });
        expect([card(), at("request"), dummy.watched]).toEqual([["This request was made as another account", "Accounts is open as @bob.", "Choose the account"], null, []]);
    });

    it("signed in as another account, on a page of its own: the press asks for the accounts to choose from", async () => {
        const { dummy, press } = await open({ ...OWN, user: "bob" });
        await press("approve-way");
        expect(dummy.did).toEqual(["choose the account"]);
    });

    it("signed in as another account, in Home's window: no way on", async () => {
        await open({ user: "bob" });
        expect(card()).toEqual(["This request was made as another account", "Accounts is open as @bob.", null]);
    });

    it("an address that names no account, or something that is no account's name, has no hint: the page goes by the plugin", async () => {
        for (const search of ["?request=p1", "?request=p1&user=", "?request=p1&user=Not%20A%20Name", `?request=p1&user=${"a".repeat(25)}`]) {
            document.body.innerHTML = '<main id="page"></main>';
            await open({}, search);
            expect([search, words("request-question")]).toEqual([search, "Allow shop to publish the pages of alice?"]);
        }
    });

    it("the request could not be read: said so with the reason, and no way on even on a page of its own", async () => {
        const { dummy, page } = await open(OWN);
        dummy.fail("request p1", "It could not be read.");
        await page.idle();
        expect([card(), at("request")]).toEqual([["The request could not be read", "It could not be read.", null], null]);
    });

    it("a watch that failed after the question was shown brings the question back when it answers again", async () => {
        const { dummy, page } = await open();
        dummy.fail("request p1", "It could not be read.");
        await page.idle();
        const failed = at("request");
        dummy.say({});
        await page.idle();
        expect([failed, words("request-question"), at("approve-title")]).toEqual([null, "Allow shop to publish the pages of alice?", null]);
    });

    it("the answer was not taken: the question stays, Not saved and the reason under the buttons, which work again", async () => {
        const { dummy, press } = await open();
        const real = dummy.answerRequest;
        dummy.answerRequest = async () => {
            throw new Error("the host did not answer");
        };
        await press("request-allow");
        const failed = [words("request-question"), words("request-note"), (at("request-allow") as HTMLButtonElement).disabled, (at("request-decline") as HTMLButtonElement).disabled];
        dummy.answerRequest = real;
        await press("request-allow");
        expect([failed, card()]).toEqual([["Allow shop to publish the pages of alice?", "Not saved: the host did not answer", false, false], ["Allowed", null, null]]);
    });

    it("the answer was refused because the request is gone: Nothing is waiting here, and no question with nothing behind it", async () => {
        const { dummy, press } = await open();
        const real = dummy.answerRequest;
        dummy.answerRequest = async () => {
            // (Somebody's answer got there first: the watch says so, and this one is refused.)
            await real("p1", false, false);
            throw new Error("that request is not waiting any more");
        };
        await press("request-allow");
        expect([card(), at("request")]).toEqual([[...NOTHING_WAITS, null], null]);
    });

    it("nobody is signed in and the address names no account: the plugin is not asked either", async () => {
        const { dummy } = await open({ user: "" }, "?request=p1");
        expect([card(), dummy.watched]).toEqual([["Sign in to answer this", null, null], []]);
    });

    it("another account signs in while the question is up: nothing of the request stays, not for a moment, and its watch is closed", async () => {
        const { dummy } = await open();
        dummy.say({ silent: true });
        dummy.signIn("bob");
        expect([at("request"), card(), dummy.open()]).toEqual([null, ["This request was made as another account", "Accounts is open as @bob.", null], []]);
    });

    it("an answer still on its way when another account signs in says nothing to that one", async () => {
        const { dummy, page } = await open();
        const { there, release } = held(dummy);
        at("request-allow")!.click();
        await there;
        dummy.signIn("bob");
        release();
        await page.idle();
        expect(card()).toEqual(["This request was made as another account", "Accounts is open as @bob.", null]);
    });

    it("what the watch of the account before says late is not shown to the next", async () => {
        // (The address names no account, so the next one's own watch is opened; the dummy answers it: none.)
        const dummy = makeDummy({ user: "alice", pageRequests: [publish("p1", "shop", "alice")], insideHome: true });
        const real = dummy.watchRequest;
        const tellers: Parameters<Dummy["watchRequest"]>[1][] = [];
        dummy.watchRequest = (id, onItem) => {
            tellers.push(onItem);
            return real(id, onItem);
        };
        const page = mountApprove(document.getElementById("page")!, dummy, "?request=p1");
        await page.idle();
        dummy.signIn("bob");
        await page.idle();
        tellers[0]({ pending: false, followed: true, data: { about: "pages", request: publish("p1", "shop", "alice") } });
        expect([tellers.length, card(), at("request")]).toEqual([2, [...NOTHING_WAITS, null], null]);
    });

    it("the page stopped: its watch is closed", async () => {
        const { dummy, page } = await open();
        const before = dummy.open();
        page.stop();
        expect([before, dummy.open()]).toEqual([["request p1"], []]);
    });

    it("signed out, and in again as the account the address names: the request is read anew, and shown", async () => {
        const { dummy, page } = await open();
        dummy.signIn("");
        await page.idle();
        const out = [card(), at("request")];
        dummy.signIn("alice");
        await page.idle();
        expect([out, words("request-question"), at("approve-title")]).toEqual([[["Sign in to answer this", null, null], null], "Allow shop to publish the pages of alice?", null]);
    });
});

describe("4. on a page of its own", () => {
    it("the same sheet, with nothing beside it", async () => {
        await open(OWN);
        expect([words("request-question"), primaries(), at("approve-way"), document.querySelectorAll("#page > *").length]).toEqual(["Allow shop to publish the pages of alice?", ["request-allow"], null, 1]);
    });

    it("Allow, taken: Allowed, one line that sends the person back to the app, and the one way on to the asking app's own site", async () => {
        const { press } = await open(OWN);
        await press("request-allow");
        expect([card(), at("approve-way")!.tagName, at("approve-way")!.getAttribute("href"), primaries()]).toEqual([["Allowed", "Go back to @shop and try again.", "Back to @shop"], "A", "https://shop.psinet.example/", ["approve-way"]]);
    });

    it("Don't allow, taken: Not allowed, and the way back alone", async () => {
        const { press } = await open(OWN);
        await press("request-decline");
        expect([card(), at("approve-way")!.getAttribute("href")]).toEqual([["Not allowed", null, "Back to @shop"], "https://shop.psinet.example/"]);
    });

    it("the app in the way back is the one in the plugin's row, whatever the address says", async () => {
        const { press } = await open(OWN, `${HERE}&app=market`);
        await press("request-allow");
        expect([words("approve-way"), at("approve-way")!.getAttribute("href")]).toEqual(["Back to @shop", "https://shop.psinet.example/"]);
    });
});
