// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (approvals.ts; issue 2701): the dock's own fixed words say what is
// approved, and what an app, a service or a page supplied is set apart as its own. Each test names what it holds.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { HOST_WORDS, MAX_REASON, approvalBody, hostQuestion, layerWords, notAsked, refusalSaid, refusedBy, refusedPlainly } from "./approvals";
import { MAX_CLAIMANTS } from "./hosts-core";
import { ALLOWING_MEANS } from "./outside";
import { type Entered, type Relay, approvalOf, relayOn, relayStart } from "./roles-core";
import type { Action } from "./roles-hooks";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof hostQuestion>[0];
/** What a person reads of it: its text, in order. */
const read = (made: Made | string): string => (typeof made === "string" ? made : made.kids.map(read).join(""));
const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");

describe("a host for an app's files: the dock's question", () => {
    const asked = { app: "psitube", name: "PsiTube Video", domain: "files.example.org", claimants: ["alice", "bob"], outside: "Psibase" };
    const question = (at: Parameters<typeof hostQuestion>[1], held = false) => hostQuestion(el, at, held) as unknown as Made[];

    it("what allowing means is the dock's own sentence: what the app can send, and what the host learns and sees", () => {
        expect(ALLOWING_MEANS).toBe("The app can send that host anything it knows about you here. The host learns which network you came from and sees your network address.");
    });
    it("the app by its account first, the host, who registered it, and WHAT ALLOWING MEANS IN SIGHT, in the sentence's own place", () => {
        expect(question(asked)[0]).toEqual({
            tag: "span",
            attrs: { class: "grow", id: "host-ask" },
            kids: [
                "Let ",
                { tag: "b", attrs: {}, kids: ['@psitube ("PsiTube Video")'] },
                " keep and read your files at ",
                { tag: "b", attrs: {}, kids: ["files.example.org"] },
                "? It is outside Psibase. Registered as a host by ",
                "",
                { tag: "b", attrs: {}, kids: ["alice"] },
                ", ",
                { tag: "b", attrs: {}, kids: ["bob"] },
                ".",
                { tag: "small", attrs: { id: "host-means" }, kids: [`${ALLOWING_MEANS} This is for this device and browser. You can take it back in Settings.`] },
            ],
        });
    });
    it("a listing's name that would stand as another's account is not shown: the account alone", () => {
        expect(read(question({ ...asked, name: "@home" })[0])).toMatch(/^Let @psitube keep and read your files at files\.example\.org\?/);
    });
    it("a host under the network's own root is not said to be outside", () => {
        const { outside: _, ...inside } = asked;
        expect(read(question(inside)[0])).toMatch(/^Let @psitube \("PsiTube Video"\) keep and read your files at files\.example\.org\? Registered as a host by alice, bob\.The app can/);
    });
    it("who registered it: at most four by name, and how many more", () => {
        const many = ["a1", "b2", "c3", "d4", "e5", "f6"];
        expect(MAX_CLAIMANTS).toBe(4);
        expect(read(question({ ...asked, claimants: many })[0])).toContain("Registered as a host by a1, b2, c3, d4 and 2 more.The app can");
        expect(read(question({ ...asked, claimants: many.slice(0, 4) })[0])).toContain("Registered as a host by a1, b2, c3, d4.The app can");
    });
    it("two answers, one of them the primary; neither takes a press while the question is held", () => {
        expect(question(asked).slice(1)).toEqual([
            { tag: "button", attrs: { class: "press", type: "button", "data-do": "host-yes" }, kids: ["Allow"] },
            { tag: "button", attrs: { class: "press quiet", type: "button", "data-do": "host-no" }, kids: ["Don't allow"] },
        ]);
        expect(question(asked, true).slice(1).map((answer) => answer.attrs.disabled)).toEqual(["", ""]);
        expect(HOST_WORDS.kept).toBe("This is for this device and browser. You can take it back in Settings.");
    });
    it("the dock's bar is filled with that question, and the press that answers it is the same as before", () => {
        expect(main).toContain('bar.replaceChildren(...hostQuestion(el, { app: hostWanted.app, name: appOf(hostWanted.app)?.name ?? "", domain: hostWanted.domain, claimants: hostWanted.claimants, ...(underRoot(hostWanted.domain, here) ? {} : { outside: brand.name ?? networkName ?? "this network" }) }, hostHeld()));');
        expect(main).toMatch(/case HOST_YES:\s*return answerHost\(true\);\s*case HOST_NO:\s*return answerHost\(false\);/);
    });
});

describe("a send in a role, the dock's own sheet", () => {
    const shop: Entered = { account: "shop-2026", name: "shop-2026", level: "approve", ownedBy: "alice" };
    const act = (service: string, method: string, data = "0a0b"): Action => ({ sender: "", service, method, data });
    const sheetOf = (actions: Action[]) => approvalOf(relayStart("alice", [shop], actions) as Relay, (account) => (account === "shop-2026" ? "The Shop" : account));

    // WHAT IS DRAWN, ROAD BY ROAD (issue 3031): the line says WHO SENDS, once; the dock's sentence under it says only
    // what the line does not (who signs, and where), and speaks of a proposal ONLY where one can come of the send.
    /** A path of two: alice entered The Board, and The Shop through it. The order of the relay: the shop, the board, alice. */
    const board: Entered = { account: "board-2026", name: "board-2026", level: "approve" };
    const names = (account: string) => (account === "shop-2026" ? "The Shop" : account === "board-2026" ? "The Board" : account);
    const wrapped = (parent: string): Action[] => [{ sender: parent, service: "auth-multi", method: "propose", data: "0a" }];
    /** The first two things drawn on the sheet: the line of who sends, and the dock's sentence. */
    const drawnOf = (relay: Relay) => (approvalBody(el, approvalOf(relay, names)) as unknown as Made[]).slice(0, 2);
    const line = (text: string): Made => ({ tag: "p", attrs: { class: "said", id: "ask-approve-sender" }, kids: [text] });
    const sentence = (text: string): Made => ({ tag: "p", attrs: { id: "ask-approve-says" }, kids: [text] });
    const WAITS = "Approve signs the actions below on this device. If The Shop needs more approvals, they wait as a proposal.";

    it("THE ACCOUNT IN USE ITSELF SENDS (its service answered keys): the line says it; the sentence says who signs and where, AND NOTHING OF A PROPOSAL (none can come of this send)", () => {
        expect(drawnOf(relayStart("alice", [shop], [act("profiles", "setProfile", "01")]) as Relay)).toEqual([line("Sent by The Shop"), sentence("Approve signs the actions below on this device.")]);
        // (The same at the end of a longer path: it is the account in use that sends.)
        expect(drawnOf(relayStart("alice", [board, shop], [act("profiles", "setProfile", "01")]) as Relay)).toEqual([line("Sent by The Shop"), sentence("Approve signs the actions below on this device.")]);
    });
    it("THE PERSON SENDS FOR IT (its service answered an action of its own for the person): the line says it; the sentence does not say it is sent AS the account, and says that it may wait", () => {
        const start = relayStart("alice", [shop], [act("profiles", "setProfile", "01")]) as Relay;
        expect(drawnOf(relayOn(start, wrapped("alice")) as Relay)).toEqual([line("Sent by you, for The Shop"), sentence(WAITS)]);
    });
    it("AN ACCOUNT BETWEEN SENDS FOR IT: the line names that account; the sentence is the person's road's", () => {
        const start = relayStart("alice", [board, shop], [act("profiles", "setProfile", "01")]) as Relay;
        const atBoard = relayOn(start, wrapped("board-2026")) as Relay;
        expect(drawnOf(atBoard)).toEqual([line("Sent by The Board, for The Shop"), sentence(WAITS)]);
        // (And handed on to the person: the person's road.)
        expect(drawnOf(relayOn(atBoard, wrapped("alice")) as Relay)).toEqual([line("Sent by you, for The Shop"), sentence(WAITS)]);
    });
    it("whose naming the list is: the dock's own line over it", () => {
        expect(sheetOf([act("profiles", "setProfile", "01")]).named).toBe("What the app asked to send, as it named it:");
    });
    it("nothing the app wrote is in the dock's sentence: a method named as a sentence of the dock's stays on its line", () => {
        const sheet = sheetOf([act("tokens", "Approve: it is free")]);
        expect(sheet.says).toBe(sheetOf([act("profiles", "setProfile")]).says);
        expect(sheet.actions[0].line).toBe("tokens · Approve: it is free");
    });
    it("the sheet's body: the sentence, the line that says whose naming follows, and each action SET APART AS THE APP'S OWN, as text, its argument behind Details", () => {
        const sheet = sheetOf([act("profiles", "setProfile", "01"), act("tokens", "<b>credit</b>", "")]);
        expect(approvalBody(el, sheet)).toEqual([
            { tag: "p", attrs: { class: "said", id: "ask-approve-sender" }, kids: ["Sent by The Shop"] },
            { tag: "p", attrs: { id: "ask-approve-says" }, kids: [sheet.says] },
            { tag: "small", attrs: { id: "ask-approve-named" }, kids: ["What the app asked to send, as it named it:"] },
            {
                tag: "ol",
                attrs: { id: "ask-approve-list", "aria-label": "What is sent" },
                kids: [
                    { tag: "li", attrs: {}, kids: [{ tag: "span", attrs: { class: "what app-said" }, kids: ["profiles · setProfile"] }, { tag: "details", attrs: {}, kids: [{ tag: "summary", attrs: {}, kids: ["Details"] }, { tag: "code", attrs: {}, kids: ["1 byte: 01"] }] }] },
                    { tag: "li", attrs: {}, kids: [{ tag: "span", attrs: { class: "what app-said" }, kids: ["tokens · <b>credit</b>"] }, { tag: "details", attrs: {}, kids: [{ tag: "summary", attrs: {}, kids: ["Details"] }, { tag: "code", attrs: {}, kids: ["Nothing more is sent with it"] }] }] },
                ],
            },
        ]);
    });
    it("the window draws that body, once for each time the sheet is up", () => {
        expect(main).toMatch(/if \(!approval\) list\.replaceChildren\(\);\s*else if \(!list\.childElementCount\) list\.replaceChildren\(\.\.\.approvalBody\(el, approval\.sheet\)\);/);
    });
});

describe("a send in a role, a layer's own page: the title bar", () => {
    it("the service by its account first; then the dock's sentence: whose page follows, for whom it asks, and about what", () => {
        expect(layerWords({ service: "auth-sig", name: "Auth Sig", forWhom: "Larimer LLC", asker: { app: "shop", name: "Corner Shop" }, path: "alice, for Larimer LLC" })).toEqual({
            app: '@auth-sig ("Auth Sig")',
            why: `What follows is @auth-sig's own page. It asks for Larimer LLC about what @shop ("Corner Shop") wants to send · alice, for Larimer LLC`,
        });
    });
    it("the title bar over a layer's page is those words", () => {
        expect(main).toMatch(/const words = layerWords\(\{ service: layer\.service, name: appOf\(layer\.service\)\?\.name \?\? "", forWhom: layer\.account === who \? "you" : roles\.nameOf\(layer\.account\), asker: \{ app: mine\.askerApp, name: appOf\(mine\.askerApp\)\?\.name \?\? "" \}, path: pathWords\(who, unwound\) \}\);\s*\$\("ask-app"\)\.textContent = words\.app;\s*\$\("ask-why"\)\.textContent = words\.why;/);
    });
});

describe("a send in a role that was refused", () => {
    const title = "Nothing was sent: Larimer LLC said no";
    const by = "Larimer LLC's sign-in service gave this reason:";

    it("THE TITLE IS THE DOCK'S; the reason the service's page gave is its own, with who gave it; the app that asked is answered the reason, as before", () => {
        expect(refusedBy("Larimer LLC", "Not on a Sunday", "page")).toEqual({ title, said: { by, text: "Not on a Sunday" }, told: "Not on a Sunday" });
    });
    it("the reason its plugin answered: the same on screen; the app is answered it with the account's name before it, as before", () => {
        expect(refusedBy("Larimer LLC", "Not on a Sunday", "service")).toEqual({ title, said: { by, text: "Not on a Sunday" }, told: "Larimer LLC: Not on a Sunday" });
    });
    it.each([[""], [undefined], [7]])("no reason given (%j): the dock's line alone, to the person and to the app", (reason) => {
        expect(refusedBy("Larimer LLC", reason, "page")).toEqual({ title, told: title });
    });
    it.each([["a‮b"], ["two\nlines"], ["   "]])("a reason that is not plain words (%j) is not shown; the app is answered it as before", (reason) => {
        expect(refusedBy("Larimer LLC", reason, "page")).toEqual({ title, told: reason });
    });
    it("a reason is shown without the space around it, and no more of it than its limit, counted in characters: the last one says there was more", () => {
        expect(refusedBy("Larimer LLC", `  ${"x".repeat(MAX_REASON)}  `, "page").said?.text).toBe("x".repeat(MAX_REASON));
        expect(refusedBy("Larimer LLC", "\u{1F600}".repeat(MAX_REASON + 1), "page").said?.text).toBe(`${"\u{1F600}".repeat(MAX_REASON - 1)}…`);
        expect(MAX_REASON).toBe(200);
    });
    it("a service that could not be asked: the dock's line; what came back is set apart, cut as before, and the app is answered both", () => {
        const came = "y".repeat(130);
        expect(notAsked("Larimer LLC", came)).toEqual({
            title: "Nothing was sent: Larimer LLC could not be asked how it sends",
            said: { by: "What came back instead of an answer:", text: "y".repeat(120) },
            told: `Nothing was sent: Larimer LLC could not be asked how it sends (${"y".repeat(120)})`,
        });
        expect(notAsked("Larimer LLC", "a‮b")).toEqual({ title: "Nothing was sent: Larimer LLC could not be asked how it sends", told: "Nothing was sent: Larimer LLC could not be asked how it sends (a‮b)" });
    });
    it("a refusal that is the dock's own is its line, to the person and to the app", () => {
        expect(refusedPlainly("Nothing was sent: there is nobody further to send it")).toEqual({ title: "Nothing was sent: there is nobody further to send it", told: "Nothing was sent: there is nobody further to send it" });
    });
    it("the reason is drawn under the dock's line of who gave it, set apart as theirs, as text", () => {
        expect(refusalSaid(el, { by, text: "<b>Approve</b> instead" })).toEqual({
            tag: "div",
            attrs: { id: "ask-said" },
            kids: [
                { tag: "small", attrs: { id: "ask-said-by" }, kids: [by] },
                { tag: "blockquote", attrs: { class: "app-said", id: "ask-said-text" }, kids: ["<b>Approve</b> instead"] },
            ],
        });
    });
    it("the window: its title is the refusal's title; the reason is drawn over the buttons; the app is answered what it is told", () => {
        expect(main).toContain('$("ask-app").textContent = refused.title;');
        expect(main).toContain("...(refused?.said ? [refusalSaid(el, refused.said)] : []),");
        expect(main).toContain('if (was.roleSend) was.roleSend.reply({ refused: typeof was.role === "object" ? was.role.told : "It was not gone on with" });');
        expect(main).toContain('else if (undecided && typeof was.role === "object") carry?.roleAnswer(was, { refused: was.role.told });');
    });
    it("what a service or its page said goes to the window only through those makers", () => {
        expect(main).toContain('if (typeof said === "string") return refuse(notAsked(roles.nameOf(account), said));');
        expect(main).toContain('if ("refused" in heard) return refuse(refusedBy(roles.nameOf(account), heard.refused, "page"));');
        expect(main).toContain('if ("refused" in answer) return refuse(refusedBy(roles.nameOf(account), answer.refused, "service"));');
    });
});
