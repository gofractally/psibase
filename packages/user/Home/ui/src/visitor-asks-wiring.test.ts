// HOW THE DOCK'S PAGE (main.ts) TAKES AN APP'S OWN ASKING FOR SIGN-IN (the library's `account.signIn()`, said by a page
// that did come up). main.ts is the page itself and is not loaded here: it is read, as open-apps-wiring.test.ts reads
// it. What the rule says is held by arrive.test.ts (`pageAsksSignIn`, `pageAskGets`, `visitorRound`); here, that the
// page's one listener goes by the rule, hands a visitor's asking to what takes the sign-in page's own (`signInAsked`)
// with nothing but what is the dock's own, and starts no round itself. The walk (e2e/visitor-asks.mjs) holds the same
// in a browser.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
/** A function of the page's, from its name to the first line that closes it. */
const body = (name: string) => {
    const from = main.indexOf(`const ${name} = (`);
    if (from < 0) throw new Error(`main.ts has no ${name}`);
    return main.slice(from, main.indexOf("\n};", from));
};
/** The one place a frame's message is taken: from its comment to the listener after it. */
const heard = main.slice(main.indexOf("// What a frame may say. Anything else is ignored."), main.indexOf('window.addEventListener("popstate"'));
/** What the listener does with `{ type: "account" }`: from its case to the next. */
const accountCase = heard.slice(heard.indexOf('        case "account":'), heard.indexOf('        case "host":'));
/** Of that, what is done for the library's asking for sign-in: from its test to the line that closes it. */
const asking = accountCase.slice(accountCase.indexOf("if (pageAsksSignIn(m.want)) {"), accountCase.indexOf("\n            }", accountCase.indexOf("if (pageAsksSignIn(m.want)) {")));

describe("an app's page asks for sign-in: who is heard", () => {
    it("the asking is read in one place, the listener of what a frame says, and handed on from nowhere else", () => {
        expect(accountCase.startsWith('        case "account":')).toBe(true);
        expect(main.split("pageAsksSignIn(").length - 1).toBe(1);
        expect(accountCase.split("pageAsksSignIn(").length - 1).toBe(1);
        // (Two callers: the sign-in page's own asking, and this one. Both in that listener.)
        expect(main.split("signInAsked(").length - 1).toBe(2);
        expect(heard.split("signInAsked(").length - 1).toBe(2);
    });
    it("ONLY A SLOT'S OWN FRAME WINDOW, AT THE APP'S OWN ORIGIN, both as the browser reports them: held before the case is reached", () => {
        const byWindow = heard.indexOf("const page = pageOfWindow(event.source);");
        const byOrigin = heard.indexOf("if (!page || event.origin !== originOf(page.app, here)) return;");
        const theApp = heard.indexOf("const app = page.app;");
        expect(byWindow).toBeGreaterThan(0);
        expect(byOrigin).toBeGreaterThan(byWindow);
        expect(theApp).toBeGreaterThan(byOrigin);
        expect(heard.indexOf('        case "account":')).toBeGreaterThan(theApp);
        // (The window is a frame the dock made and still holds: nothing else is a page.)
        expect(body("pageOfWindow")).toContain("for (const [id, shown] of pages) if (shown.frame.contentWindow === source) return { id, ...shown };");
    });
    it("not a page the dock did not load, though it is of the app's own origin in the slot's own frame: over before the case", () => {
        const left = heard.indexOf('if (left.has(app) && m.type !== "go") return;');
        expect(left).toBeGreaterThan(heard.indexOf("const app = page.app;"));
        expect(heard.indexOf('        case "account":')).toBeGreaterThan(left);
    });
});

describe("an app's page asks for sign-in: what the page does", () => {
    it("BY THE RULE, with who the dock KNOWS is there: not `who` alone, which says nobody while nothing is known yet", () => {
        expect(asking).toContain("const gets = pageAskGets(knownWho(answered, who));");
    });
    it("A VISITOR: handed to what takes the sign-in page's own asking, with the app the window is known by and the slot's own frame", () => {
        expect(asking).toContain('if (gets === "round") return signInAsked(app, page.frame);');
    });
    it("AN ACCOUNT: its own panel, and only for the app in front, as before", () => {
        expect(asking).toContain('return void (gets === "panel" && app === active && openPanel("me"));');
    });
    it("the asking is ruled before anything else of the case, and nothing after it is reached", () => {
        const lines = accountCase.split("\n").filter((line) => line.trim() && !line.trim().startsWith("//"));
        expect(lines[1].trim()).toBe("if (pageAsksSignIn(m.want)) {");
        expect(asking.trimEnd().endsWith('return void (gets === "panel" && app === active && openPanel("me"));')).toBe(true);
    });
    it("NOTHING THE MESSAGE CARRIES IS USED but the word that it is this asking: no address, no path, no app, no name", () => {
        expect(asking.match(/\bm\.\w+/g)).toEqual(["m.want"]);
        expect(asking).not.toMatch(/event\.data|location\.|history\.|\bshow\(/);
    });
    it("THE LISTENER STARTS NO ROUND ITSELF: the round is made in one place for a visitor, and by the bar's own two presses", () => {
        expect(heard).not.toContain("account.signIn(");
        expect(main.split("account.signIn(").length - 1).toBe(3);
        expect(body("sendVisitor")).toContain("void account.signIn({ path: placeForRound() })");
    });
});

describe("the round an app's page asks for is the sign-in page's: the bar's own, once for a place", () => {
    it("ruled on once for a frame, only for the frame the slot holds, and never for a page the dock did not load", () => {
        const asked = body("signInAsked");
        expect(asked).toContain("if (frames.get(app) !== frame || left.has(app) || atSignIn.has(frame)) return;");
        expect(asked.indexOf("atSignIn.add(frame);")).toBeGreaterThan(asked.indexOf("atSignIn.has(frame)) return;"));
        expect(asked.indexOf("sendVisitor(app);")).toBeGreaterThan(asked.indexOf("atSignIn.add(frame);"));
        expect(asked).toContain("if (app === active) draw();");
    });
    it("only for a visitor KNOWN to be one, the app in front and a frame that asked; one round at a time", () => {
        expect(body("sendVisitor")).toContain("if (sending !== undefined || app !== active || !frame || !atSignIn.has(frame) || knownWho(answered, who) !== null) return;");
    });
    it("ONCE FOR A PLACE, and the place is the tab's own address without its fragment: the dock's, nothing a page said", () => {
        expect(body("sendVisitor")).toContain('if (visitorRound(tabKeeper(), withoutFragment(hereNow()).place, Date.now()) !== "round") return;');
    });
    it("an app that asked behind another, or behind the welcome, is ruled when it comes to the front", () => {
        expect(body("showVisitor").trimEnd().endsWith("sendVisitor(app);")).toBe(true);
    });
});

describe("the place of a page that asked for somebody, while the dock's words are over it", () => {
    it("NOT DRAWN, AND NO PRESS OR KEY REACHES IT: the one place a frame becomes visible or pressable holds a frame that asked as it holds a covered slot", () => {
        const slot = body("slotIs");
        // (And, since gofractally/psibase#2905, the app the dock's note is over because this device cannot sign: key-round.ts.)
        expect(slot).toContain("const covered = !!slot.cover || atSignIn.has(frame) || keys.note()?.app === app;");
        expect(slot).toContain('if (covered) frame.dataset.waiting = "1";');
        expect(slot).toContain('frame.toggleAttribute("inert", covered || underAsk || underBackground);');
        expect(slot).toContain("if (covered && document.activeElement === frame) frame.blur();");
        // (No other test of the slot's cover is left in it for those three.)
        expect(slot).not.toMatch(/if \(slot\.cover\) frame\.dataset\.waiting|"inert", !!slot\.cover|if \(slot\.cover && document\.activeElement/);
    });
    it("said to that one place as soon as the frame is known to have asked, before anything is drawn", () => {
        const asked = body("signInAsked");
        const again = asked.indexOf("if (slot) slotIs(app, frame, slot);");
        expect(asked).toContain("const slot = slots.get(app);");
        expect(again).toBeGreaterThan(asked.indexOf("atSignIn.add(frame);"));
        expect(asked.indexOf("sendVisitor(app);")).toBeGreaterThan(again);
    });
    it("the dock's words are over it for a visitor: that it is taking them, or its line; with the cover", () => {
        const draw = body("draw");
        expect(draw).toContain("const told = !who && !going && !!frontFrame && atSignIn.has(frontFrame);");
        expect(draw).toContain('$("cover").hidden = !mute && !gone && !going && !told;');
        expect(draw).toContain("if ((mute || told) && active && !who) {");
    });
});
