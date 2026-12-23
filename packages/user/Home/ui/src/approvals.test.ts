// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (approvals.ts; issue 2701): the dock's own fixed words say what is
// approved, and what an app, a service or a page supplied is set apart as its own. Each test names what it holds.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { HOST_WORDS, MAX_REASON, approvalBody, blockOffer, hostQuestion, layerWords, notAsked, refusalSaid, refusedBy, refusedPlainly } from "./approvals";
import { MAX_CLAIMANTS } from "./hosts-core";
import { ALLOWING_MEANS } from "./outside";
import { type Entered, type Relay, approvalOf, relayStart } from "./roles-core";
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
    it("where a \"Don't allow\" cannot be kept, the line that says so stands in the question, after what allowing means; the two answers are as ever", () => {
        const UNKEPT = "“Don't allow” will not be remembered: your settings cannot be read.";
        const [kept, unkept] = [question(asked), hostQuestion(el, asked, false, UNKEPT) as unknown as Made[]];
        const smalls = (of: Made[]) => (of[0].kids.filter((kid) => typeof kid !== "string" && kid.tag === "small") as Made[]).map((small) => [small.attrs.id, read(small)]);
        expect(smalls(kept)).toEqual([["host-means", `${ALLOWING_MEANS} This is for this device and browser. You can take it back in Settings.`]]);
        expect(smalls(unkept)).toEqual([
            ["host-means", `${ALLOWING_MEANS} This is for this device and browser. You can take it back in Settings.`],
            ["host-unkept", UNKEPT],
        ]);
        // (The line is the last thing of the sentence's own place, and nothing else of the question is another.)
        expect([(unkept[0].kids.at(-1) as Made).attrs.id, unkept[0].kids.slice(0, -1), unkept.slice(1)]).toEqual(["host-unkept", kept[0].kids, kept.slice(1)]);
    });
    it("the dock's bar is filled with that question, and the press that answers it is the same as before", () => {
        expect(main).toContain('bar.replaceChildren(...hostQuestion(el, { app: hostWanted.app, name: appOf(hostWanted.app)?.name ?? "", domain: hostWanted.domain, claimants: hostWanted.claimants, ...(underRoot(hostWanted.domain, here) ? {} : { outside: brand.name ?? networkName ?? "this network" }) }, hostHeld(), settingsOffWords()?.deny));');
        expect(main).toMatch(/case HOST_YES:\s*return answerHost\(true\);\s*case HOST_NO:\s*return answerHost\(false\);/);
    });
});

describe("an app that asked again at once: the dock's offer to block it", () => {
    const shop = { app: "shop", name: "Corner Shop" };
    const offer = (narrow: boolean, off?: Parameters<typeof blockOffer>[3]) => blockOffer(el, shop, narrow, off) as unknown as Made[];
    const OFF = { said: (who: string) => `Blocking ${who} is off:`, then: "your settings cannot be read.", go: "Settings" };

    it("the dock's question, Block, and Not now; on a phone the short question and a close control", () => {
        expect(offer(false)).toEqual([
            { tag: "span", attrs: { class: "grow", id: "block-offer" }, kids: [{ tag: "b", attrs: {}, kids: ['Block @shop ("Corner Shop") from making requests?'] }, " ", "You can re-enable it in Settings."] },
            { tag: "button", attrs: { class: "press", type: "button", "data-do": "block-yes" }, kids: ["Block"] },
            { tag: "button", attrs: { class: "press quiet", type: "button", "data-do": "block-no" }, kids: ["Not now"] },
        ]);
        expect(offer(true)).toEqual([
            { tag: "span", attrs: { class: "grow", id: "block-offer" }, kids: [{ tag: "b", attrs: {}, kids: ["Block @shop?"] }, " ", "Re-enable in Settings."] },
            { tag: "button", attrs: { class: "press", type: "button", "data-do": "block-yes" }, kids: ["Block"] },
            { tag: "button", attrs: { class: "bar-x", type: "button", "data-do": "block-no", "aria-label": "Not now", title: "Not now" }, kids: ["×"] },
        ]);
    });
    it("where a block could not be kept there is NO Block to press: the line says why, and its one press leads to Settings", () => {
        expect(offer(false, OFF)).toEqual([
            { tag: "span", attrs: { class: "grow", id: "block-offer", role: "status" }, kids: [{ tag: "b", attrs: {}, kids: ['Blocking @shop ("Corner Shop") is off:'] }, " ", "your settings cannot be read."] },
            { tag: "button", attrs: { class: "press", type: "button", "data-do": "block-go" }, kids: ["Settings"] },
            { tag: "button", attrs: { class: "press quiet", type: "button", "data-do": "block-no" }, kids: ["Not now"] },
        ]);
        // (A phone: the account alone, and the close control as ever.)
        expect(offer(true, OFF)).toEqual([
            { tag: "span", attrs: { class: "grow", id: "block-offer", role: "status" }, kids: [{ tag: "b", attrs: {}, kids: ["Blocking @shop is off:"] }, " ", "your settings cannot be read."] },
            { tag: "button", attrs: { class: "press", type: "button", "data-do": "block-go" }, kids: ["Settings"] },
            { tag: "button", attrs: { class: "bar-x", type: "button", "data-do": "block-no", "aria-label": "Not now", title: "Not now" }, kids: ["×"] },
        ]);
    });
});

describe("a send in a role, the dock's own sheet", () => {
    const shop: Entered = { account: "shop-2026", name: "shop-2026", level: "approve", ownedBy: "alice" };
    const act = (service: string, method: string, data = "0a0b"): Action => ({ sender: "", service, method, data });
    const sheetOf = (actions: Action[]) => approvalOf(relayStart("alice", [shop], actions) as Relay, (account) => (account === "shop-2026" ? "The Shop" : account));

    it("THE DOCK'S OWN SENTENCE says what Approve does: who signs, where, as whom it is sent, and that it may wait; and whose naming the list is", () => {
        const sheet = sheetOf([act("profiles", "setProfile", "01")]);
        expect(sheet.says).toBe("Approve signs the actions below on this device and sends them as The Shop. If The Shop needs more approvals, they wait as a proposal.");
        expect(sheet.named).toBe("What the app asked to send, as it named it:");
    });
    it("nothing the app wrote is in the dock's sentence: a method named as a sentence of the dock's stays on its line", () => {
        const sheet = sheetOf([act("tokens", "Approve: it is free")]);
        expect(sheet.says).toBe(sheetOf([act("profiles", "setProfile")]).says);
        expect(sheet.actions[0].line).toBe("tokens · Approve: it is free");
    });
    it("the sheet's body: the sentence, the line that says whose naming follows, and each action SET APART AS THE APP'S OWN, as text, its argument behind Details", () => {
        const sheet = sheetOf([act("profiles", "setProfile", "01"), act("tokens", "<b>credit</b>", "")]);
        expect(approvalBody(el, sheet)).toEqual([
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
