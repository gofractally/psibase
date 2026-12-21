// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (approvals.ts; issue 2701): the dock's own fixed words say what is
// approved, and what an app, a service or a page supplied is set apart as its own. Each test names what it holds.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { HOST_WORDS, MAX_REASON, approvalBody, hostAsked, hostListAsked, hostListWords, hostQuestion, layerWords, notAsked, refusalSaid, refusedBy, refusedPlainly } from "./approvals";
import { MAX_CLAIMANTS, hostVerdict, lineHost } from "./hosts-core";
import { ALLOWING_MEANS, ALLOWING_MEANS_EACH } from "./outside";
import { type Entered, type Relay, approvalOf, relayStart } from "./roles-core";
import type { Action } from "./roles-hooks";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof hostQuestion>[0];
/** What a person reads of it: its text, in order. */
const read = (made: Made | string): string => (typeof made === "string" ? made : made.kids.map(read).join(""));
const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");

describe("a host for an app's files: the dock's question", () => {
    const asked = { app: "psitube", name: "PsiTube Video", kind: "files" as const, domain: "files.example.org", claimants: ["alice", "bob"], outside: "Psibase" };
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
    it("the press that answers it is the same as before", () => {
        expect(main).toMatch(/case HOST_YES:\s*return answerHost\(true\);\s*case HOST_NO:\s*return answerHost\(false\);/);
    });
});

// ANY https SERVER AN APP WANTS TO CONTACT (the owner, 20 Dec 2026, relayed): the same question in the same bar, and a
// sentence that says only what the registry knows of the host. What allowing means, and the two answers, are the same.
describe("a server an app wants to contact: the dock's question", () => {
    const question = (at: Parameters<typeof hostQuestion>[1], held = false) => hostQuestion(el, at, held) as unknown as Made[];
    const app = { app: "wallet", name: "Pocket Wallet" };
    const others = { ...app, kind: "contact" as const, domain: "kumo.example", claimants: ["otherhost", "kumo-2"], outside: "Psibase" };
    const nobody = { ...app, kind: "contact" as const, domain: "btc.example.org:8332", claimants: [], outside: "Psibase" };
    const ported = { ...app, kind: "contact" as const, domain: "kumo.example:8443", claimants: ["otherhost"], outside: "Psibase" };
    const after = `${ALLOWING_MEANS} ${HOST_WORDS.kept}`;

    it("REGISTERED AS A HOST BY OTHERS: to contact it, and who registered it; nothing is called the person's", () => {
        expect(read(question(others)[0])).toBe(`Let @wallet ("Pocket Wallet") contact kumo.example? It is outside Psibase. Registered as a host by otherhost, kumo-2.${after}`);
    });
    it("(under the network's own root it is not said to be outside)", () => {
        const { outside: _, ...inside } = others;
        expect(read(question(inside)[0])).toBe(`Let @wallet ("Pocket Wallet") contact kumo.example? Registered as a host by otherhost, kumo-2.${after}`);
    });
    it("NOBODY REGISTERED IT: a server outside the network that nobody here vouches for", () => {
        expect(read(question(nobody)[0])).toBe(`Let @wallet ("Pocket Wallet") contact btc.example.org:8332? It is a server outside Psibase. Nobody here vouches for it.${after}`);
    });
    it("(asked with no network named, it still says that nobody vouches, and names none)", () => {
        const { outside: _, ...unnamed } = nobody;
        expect(read(question(unnamed)[0])).toBe(`Let @wallet ("Pocket Wallet") contact btc.example.org:8332? Nobody here vouches for it.${after}`);
    });
    it("A HOST WITH A PORT WHOSE NAME IS REGISTERED: what is registered is the name, and the sentence says so", () => {
        expect(read(question(ported)[0])).toBe(`Let @wallet ("Pocket Wallet") contact kumo.example:8443? It is outside Psibase. kumo.example is registered as a host by otherhost.${after}`);
    });
    it("the host is set in bold as it was asked, its port with it; and so is the name that is registered", () => {
        const bold = (question(ported)[0].kids.filter((kid) => typeof kid !== "string" && kid.tag === "b") as Made[]).map(read);
        expect(bold).toEqual(['@wallet ("Pocket Wallet")', "kumo.example:8443", "kumo.example", "otherhost"]);
    });
    it.each([["others", others], ["nobody", nobody], ["a port", ported]])("what allowing means is in the question's own place, and the two answers are the same two, held while the question is new: %s", (_which, at) => {
        expect([question(at, true)[0].kids.at(-1), ...question(at, true).slice(1)]).toEqual([
            { tag: "small", attrs: { id: "host-means" }, kids: [after] },
            { tag: "button", attrs: { class: "press", type: "button", "data-do": "host-yes", disabled: "" }, kids: ["Allow"] },
            { tag: "button", attrs: { class: "press quiet", type: "button", "data-do": "host-no", disabled: "" }, kids: ["Don't allow"] },
        ]);
    });

    // FROM THE REGISTRY'S ANSWER TO THE BAR (hosts-core.ts `hostVerdict`; main.ts hands the bar `hostAsked` of it).
    const here = { host: "home.psinet.example" };
    const drawn = (host: string, registered: string[], mine: string[], at: { network: string | undefined } = { network: "Psinet" }) => {
        const verdict = hostVerdict(host, here, { registered, mine });
        if (!("ask" in verdict)) throw new Error(`${host} is not asked about`);
        return { line: lineHost(verdict.ask), asked: hostAsked({ app: "wallet", ...verdict.ask }, { listed: "Pocket Wallet", where: here, ...at }) };
    };
    it("what the bar is handed: the app with its listing's name, the host as asked, who is named, and the network it is outside of", () => {
        expect(drawn("btc.example.org:8332", [], []).asked).toEqual({ app: "wallet", name: "Pocket Wallet", kind: "contact", domain: "btc.example.org:8332", claimants: [], outside: "Psinet" });
    });
    it("an app with no listing has no name beside its account", () => {
        expect(hostAsked({ app: "wallet", kind: "contact", host: "kumo.example", claimants: ["otherhost"] }, { listed: undefined, where: here, network: "Psinet" }).name).toBe("");
    });
    it("a network with no name of its own is \"this network\"", () => {
        expect(drawn("btc.example.org", [], [], { network: undefined }).asked.outside).toBe("this network");
    });
    it("a host under the network's own root is not said to be outside, with a port or without", () => {
        expect([drawn("hosta.psinet.example", ["hosta"], []).asked, drawn("hosta.psinet.example:8443", ["hosta"], []).asked].map((asked) => "outside" in asked)).toEqual([false, false]);
    });
    it("the person's own host is handed on as the question about their files, as before", () => {
        expect(drawn("nordhost.example", ["nordhost"], ["nordhost"]).asked).toEqual({ app: "wallet", name: "Pocket Wallet", kind: "files", domain: "nordhost.example", claimants: ["nordhost"], outside: "Psinet" });
    });
    it.each([
        ["kumo.example", ["otherhost"]],
        ["btc.example.org:8332", []],
        ["kumo.example:8443", ["otherhost"]],
    ])("THE LINE \"ALLOW\" WRITES IS THE HOST THE PERSON IS SHOWN, in bold, in the question: %s", (host, registered) => {
        const { line, asked } = drawn(host, registered, ["nordhost"]);
        expect([line, read(question(asked)[0].kids[3] as Made)]).toEqual([host, host]);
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

// A LIST OF SERVERS, ASKED ONCE (hosts-list-core.ts; the sheet: hosts-list.tsx): the words of the question about one
// host, said once for the list and row by row.
describe("a list of servers an app wants to contact: the sheet's words", () => {
    const here = { host: "home.psinet.example" };
    const at = { listed: "Pocket Wallet", where: here, network: "Psibase" };
    const nobody = (host: string) => ({ kind: "contact" as const, host, claimants: [] });
    const five = ["ethereum-rpc.example.com", "eth.example.org", "1rpc.example", "beacon.example.com:8443", "lodestar.example.io"].map(nobody);
    const words = (rows: Parameters<typeof hostListAsked>[0]["rows"], ticked = rows.length, over: Partial<typeof at> = {}) => hostListWords(hostListAsked({ app: "wallet", rows }, { ...at, ...over }), ticked);
    const inside = { kind: "contact" as const, host: "rpc.psinet.example", claimants: ["hosting-co1"] };
    const others = { kind: "contact" as const, host: "kumo.example", claimants: ["otherhost", "kumo-2"] };

    it("the title is the question, the app by its account first", () => {
        expect(words(five).title).toBe('Let @wallet ("Pocket Wallet") contact these servers?');
    });
    it("an app with no listing is named by its account alone", () => {
        expect(words(five, 5, { listed: undefined }).title).toBe("Let @wallet contact these servers?");
    });
    it("ONE LINE FOR ALL where every host is outside the network", () => {
        expect(words(five).outside).toBe("They are outside Psibase.");
    });
    it("a network with no name of its own is \"this network\"", () => {
        expect(words(five, 5, { network: undefined }).outside).toBe("They are outside this network.");
    });
    it("a row for each host, in order: the host EXACTLY AS IT WILL BE REQUESTED, its port with it, and what the registry knows of it", () => {
        expect(words(five).rows).toEqual([
            { host: "ethereum-rpc.example.com", known: "Nobody here vouches for it." },
            { host: "eth.example.org", known: "Nobody here vouches for it." },
            { host: "1rpc.example", known: "Nobody here vouches for it." },
            { host: "beacon.example.com:8443", known: "Nobody here vouches for it." },
            { host: "lodestar.example.io", known: "Nobody here vouches for it." },
        ]);
    });
    it("registered by others: who registered it, and nothing called the person's", () => {
        expect(words([others, ...five]).rows[0]).toEqual({ host: "kumo.example", known: "Registered as a host by otherhost, kumo-2." });
    });
    it("at most four by name, and how many more", () => {
        const many = ["a1", "b2", "c3", "d4", "e5", "f6"];
        expect([words([{ ...others, claimants: many }, ...five]).rows[0].known, words([{ ...others, claimants: many.slice(0, 4) }, ...five]).rows[0].known]).toEqual(["Registered as a host by a1, b2, c3, d4 and 2 more.", "Registered as a host by a1, b2, c3, d4."]);
    });
    it("a host with a port whose NAME is registered: what is registered is the name", () => {
        expect(words([{ ...others, host: "kumo.example:8443" }, ...five]).rows[0]).toEqual({ host: "kumo.example:8443", known: "kumo.example is registered as a host by otherhost, kumo-2." });
    });
    it("the person's own registered host: their files, as the question about one host says it", () => {
        expect(words([{ kind: "files", host: "nordhost.example", claimants: ["nordhost"] }, ...five]).rows[0]).toEqual({ host: "nordhost.example", known: "To keep and read your files there. Registered as a host by nordhost." });
    });
    it("what allowing means, for each server that is allowed, and where it is taken back", () => {
        expect(ALLOWING_MEANS_EACH).toBe("The app can send each server you allow anything it knows about you here. Each learns which network you came from and sees your network address.");
        expect(words(five).means).toBe(`${ALLOWING_MEANS_EACH} This is for this device and browser. You can take it back in Settings.`);
    });
    it("the two answers are the question's about one host", () => {
        expect([words(five).allow, words(five).deny]).toEqual(["Allow", "Don't allow"]);
    });
    it("\"ALLOW\" IS OFF WHILE NO ROW IS TICKED, and the reason is said", () => {
        expect(words(five, 0).why).toBe("No server is ticked.");
    });
    it("with a row ticked there is no such reason: \"Allow\" is on", () => {
        expect([words(five, 1).why, words(five, 5).why]).toEqual([undefined, undefined]);
    });
    it("the sheet's close is called so", () => {
        expect(words(five).close).toBe("Close");
    });

    it("ONE ROW: \"this server\", \"It is\", and the sentence of the question about one host", () => {
        const one = words([five[3]]);
        expect([one.title, one.outside, one.means]).toEqual(['Let @wallet ("Pocket Wallet") contact this server?', "It is outside Psibase.", `${ALLOWING_MEANS} This is for this device and browser. You can take it back in Settings.`]);
    });
    it("NO HOST IS OUTSIDE: no line for all, and no row says so", () => {
        const none = words([inside, { ...inside, host: "psinet.example" }]);
        expect([none.outside, none.rows.map((row) => row.known)]).toEqual([undefined, ["Registered as a host by hosting-co1.", "Registered as a host by hosting-co1."]]);
    });
    it("A MIXED LIST HAS NO LINE FOR ALL: it is said of each row it is true of, and of no other", () => {
        const mixed = words([inside, five[0], others]);
        expect([mixed.outside, mixed.rows.map((row) => row.known)]).toEqual([undefined, ["Registered as a host by hosting-co1.", "Outside Psibase. Nobody here vouches for it.", "Outside Psibase. Registered as a host by otherhost, kumo-2."]]);
    });
    it("what is outside is said by whole labels of the network's root: a look-alike is outside", () => {
        expect(hostListAsked({ app: "wallet", rows: [inside, nobody("notpsinet.example"), nobody("psinet.example.org:8443"), nobody("rpc.psinet.example:8443")] }, at).rows.map((row) => row.outside)).toEqual([false, true, true, false]);
    });
});
