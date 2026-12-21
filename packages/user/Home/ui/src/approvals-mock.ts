// HOME · WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, ON THE DUMMY-HOOKS PAGE (launcher-mock.tsx; approvals.ts): the
// questions of the dock's bar (a host for an app's files; a page of another network; an app that asked again at
// once), its note that this browser and this page are entered as two accounts, the landing page's line about an
// account's own address, and the window of a send in a role in its three states (the dock's own sheet; a layer's own
// page; refused).
// Drawn with Home's own style sheets, by the builders Home's page draws them with, on sample words; the window's
// frame is put together here as main.ts `drawRoleAsk` puts it together (its title bar, strip and foot are the page's).
//
// A QUESTION WITH ANSWERS OF THE DOCK'S OWN IS LIVE (issue 2945): its answers are held by what holds them in the
// dock's page (answer-hold.ts), told what main.ts tells it (the question that is up, each time it is drawn), and a
// press that comes through is heard as the dock's page hears one and takes the question down. `window.answerPlay`
// is how a walk plays such a question and reads it (`played`). The rest are PICTURES: a press does nothing there.
//
// THE STATES (a fragment of the address; each with `-long` for long names and long words):
//   #host-ask        an app asks for a host for its files (live)
//   #outside-ask     an app wants to open a page of another network in a window of its own (live)
//   #block-offer     an app asked again at once: the offer to block it (live; "Not now" is its close, never held)
//   #role-approve    a send in a role: the dock's own sheet, before a key is used (live: "Approve" is its answer,
//                    "Cancel" and the window's close are its closes; the keys go to "Approve" when its first hold ends)
//   #role-left       a role was left without the person asking: the dock's notice, over everything (live: "OK" is
//                    its answer; the keys are on the notice's card until its first hold ends, then on "OK")
//   #apart-note      this browser is entered as one account and this page as another: the dock's note over the
//                    stage (live: both "Continue as …" and "Sign out" are its answers; it has no close)
//   #stray-line      an address named an account that is not an app: the landing page's line, with the dock's one
//                    link to an account's own address (live: the link is its answer, and the line stays when it
//                    is followed. THE LINK LEADS TO A BLANK PAGE here: nothing is asked of any host. The home
//                    screen is left under the line here; the dock's page shows the line alone)
//   #role-layer      a send in a role: the page of the account's own sign-in service is up
//   #role-refused    a send in a role that the account's service refused, with the reason it gave
//   #page-ask        another app's own page in the dock's sheet. NOT A PICTURE: the sheet and the frame are kept by
//                    what keeps them in the dock's page (ask-hold-frame.ts, by the rule of ask-hold.ts), and the page
//                    in the frame is PLAYED: it says nothing by itself, a walk says when it says hello, how tall it
//                    is and when it grows, and reads every press and key it was given (`ASKED_PAGE`, `askPlay`)
import { STANDING_MS } from "../../../CommonApi/common/packages/common-lib/src/standing";
import { answerHold } from "./answer-hold";
import { answerParts } from "./answer-parts";
import { ROLE_APPROVE_ID, STRAY_OPEN_ID, approvalBody, approveAnswer, blockOffer, hostQuestion, layerWords, opensOutside, outsideQuestion, partedQuestion, refusalSaid, refusedBy, roleLeftNotice } from "./approvals";
import { askingWords, blockWords, namedApp, outsideWords, strayWords } from "./arrive";
import { ASK_HOLD_MS } from "./ask-hold";
import { partedNote } from "./desk";
import { type HoldClock, holdAsk } from "./ask-hold-frame";
import { type Entered, type Relay, approvalOf, pathWords, relayStart, roleLeftWords, stripOf } from "./roles-core";
import "./roles.css";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

const SHORT_APP = { app: "psitube", name: "PsiTube Video" };
const LONG_APP = { app: "a-very-long-acct1", name: "The Longest Name An App's Listing Can Have, Give Or Take" };
const LONG_ACCOUNT = "The Amalgamated Union of Longshore Workers, Local 2026";
const LONG_REASON = "We do not send on a Sunday, nor on any day on which fewer than three of the five of us have read what is to be sent; ask again on Monday, and bring the minutes of the meeting with you. Thank you all the same.";
/** The page of an account's own sign-in service, as a sample: its own words and its own press, in its own frame. */
const LAYER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 12px">Two of three owners must approve what Larimer LLC sends.</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Propose to the owners</button></body>`;

/**
 * ANOTHER APP'S OWN PAGE IN THE DOCK'S SHEET, PLAYED. Two buttons one over the other, 52 px from top to top, under two
 * lines of its own and A FIELD TO TYPE IN (as the approval pages of Contacts and of Files have one); a line that
 * comes late over the buttons (`grow`) moves them down, and with 52 px of it "Approve" stands exactly where "Decline"
 * stood. IT SAYS NOTHING BY ITSELF: `played` in its window is how a walk has it say
 * its hello and its height (its own, or what the walk gives), has it grow, and has it put its keys on a button; and
 * `played.got` is every press and every key the page was given, with what it was given on.
 *
 * `#page-ask-live` IS THE SAME PAGE PLAYING ITSELF, for somebody who looks: it says its hello as it loads and its
 * height a moment later, and a third button of its own makes it grow by 52 px each time it is pressed. AND IT GROWS
 * BY ITSELF, ONCE, a moment after the first letter typed in its field (a line that comes late while a person types):
 * the sheet is held again, and what is typed meanwhile is in the field.
 */
const ASKED_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;font:14px/1.45 system-ui,sans-serif"><main id="page" style="padding:16px"><p style="margin:0 0 12px;font-weight:600">Send 0.2500 PSI to @psitube?</p><p style="margin:0 0 12px">From your wallet, once.</p><input id="note" type="text" autocomplete="off" aria-label="Note" placeholder="Note" style="display:block;box-sizing:border-box;width:100%;height:36px;margin:0 0 12px;padding:0 10px;border:1px solid #8a94a3;border-radius:8px;background:none;color:inherit;font:inherit"><div id="late" style="height:0;overflow:hidden">Your balance after it: 11.7500 PSI</div><button id="approve" type="button" style="display:block;box-sizing:border-box;width:100%;height:44px;margin:0 0 8px;border:0;border-radius:8px;background:#2563eb;color:#fff;font:inherit">Approve</button><button id="decline" type="button" style="display:block;box-sizing:border-box;width:100%;height:44px;margin:0;border:1px solid #8a94a3;border-radius:8px;background:none;color:inherit;font:inherit">Decline</button></main><script>
const got = [];
for (const type of ["pointerdown", "pointerup", "touchstart", "touchend", "click", "keydown", "keyup"]) addEventListener(type, (event) => got.push({ type, on: (event.target && event.target.id) || "page", key: event.key || "" }), true);
const say = (message) => parent.postMessage({ dock: 1, ...message }, "*");
const own = () => Math.ceil(document.getElementById("page").getBoundingClientRect().height);
window.played = {
    got,
    own,
    hello: () => say({ type: "hello" }),
    height: (said) => say({ type: "height", height: said === undefined ? own() : said }),
    grow: (by) => {
        const late = document.getElementById("late");
        late.style.height = parseFloat(late.style.height) + by + "px";
        say({ type: "height", height: own() });
    },
    keysTo: (id) => document.getElementById(id).focus({ preventScroll: true }),
};
</script></body>`;
const LIVE = `<script>
document.getElementById("page").insertAdjacentHTML("beforeend", '<button id="more" type="button" style="display:block;margin:12px 0 0;padding:0;border:0;background:none;color:inherit;font:inherit;text-decoration:underline">Show my balance</button>');
document.getElementById("more").addEventListener("click", () => window.played.grow(52));
document.getElementById("note").addEventListener("input", () => setTimeout(() => window.played.grow(52), 1200), { once: true });
window.played.hello();
setTimeout(() => window.played.height(), 400);
</script>`;

/**
 * THE CLOCK OF THE PLAYED SHEET: the page's own time and timers until a walk stops it (`stop`); from then on it
 * stands still but for what the walk lets pass (`pass`), so that "while it is held" and "the hold's whole time
 * later" are what the walk says they are, and not how fast the machine is.
 */
const playedClock = (): HoldClock & { stop(): void; pass(ms: number): void } => {
    type Due = { at: number; run: () => void; timer?: number };
    let stopped: number | undefined;
    const due: Due[] = [];
    const now = () => stopped ?? performance.now();
    const runs = (one: Due) => {
        if (!due.includes(one)) return;
        due.splice(due.indexOf(one), 1);
        one.run();
    };
    return {
        now,
        later(run, ms) {
            const one: Due = { at: now() + ms, run };
            if (stopped === undefined) one.timer = window.setTimeout(() => runs(one), ms);
            due.push(one);
            return one;
        },
        never(one) {
            if (!due.includes(one as Due)) return;
            window.clearTimeout((one as Due).timer);
            due.splice(due.indexOf(one as Due), 1);
        },
        stop() {
            if (stopped !== undefined) return;
            stopped = performance.now();
            for (const one of due) window.clearTimeout(one.timer);
        },
        pass(ms) {
            if (stopped === undefined) return;
            const to = stopped + ms;
            for (let next = due.filter((one) => one.at <= to).sort((a, b) => a.at - b.at)[0]; next; next = due.filter((one) => one.at <= to).sort((a, b) => a.at - b.at)[0]) {
                stopped = Math.max(stopped, next.at);
                runs(next);
            }
            stopped = to;
        },
    };
};
/** The played sheet that is up: how it is taken down. */
let askedUp: (() => void) | undefined;

/**
 * A QUESTION OF THE DOCK'S OWN, LIVE AND PLAYED. Its answers are held by answer-hold.ts, which is told what main.ts
 * tells it: which question is up, each time the element is drawn. The page's own listener hears a press as the
 * dock's does (on the document, after the element), notes what was pressed, and takes the question down, as the
 * dock's page does at an answer or at the question's close.
 *
 * `window.answerPlay` IS HOW A WALK PLAYS IT AND READS IT:
 *   got           what the page's own listener heard pressed, in order (`data-do`; "continue-1", "continue-2" for
 *                 the note's `data-continue` presses; a link's name in the page): a held press is not among them
 *   clock         the clock of the hold: the page's own time until `stop`; from then it stands but for `pass`
 *   ms            how long this question's answers must have stood
 *   ask()         the question comes up anew, as when it is asked again: ANOTHER question, drawn where this one is
 *   draw(words)   the dock's page draws again, as it does for anything that changes: with the long words ("long":
 *                 the names an app's listing gives arrived, and the answers stand elsewhere) or the short ones
 */
type Played = { got: string[]; clock: { stop(): void; pass(ms: number): void }; ms: number; ask(): void; draw(words?: "long" | "short"): void };
const played = (how: {
    /** The element the question is drawn in (the dock's bar; a sheet). */
    within: HTMLElement;
    /** How long its answers are held: none said, the pages' own moment. */
    ms?: number;
    /** Draws what the element shows now, as the dock's page draws it: the question (`up`), with long words or short; or nothing of it. `anew`: the question comes up, at first and each time it is asked. */
    draw(up: boolean, long: boolean, anew: boolean): void;
    long: boolean;
    /** Where the keys go when the question's first hold ends, and from where (answer-hold.ts): none, they are neither taken nor given. */
    keys?: { from: unknown; to(): HTMLElement | null };
    /** The boxes whose size moves the answers (answer-parts.ts): none said, the element itself. */
    sizes?: () => (Element | null)[];
    /** An answer does not take the question down (a link, which the browser follows by itself): none said, it does. */
    stays?: boolean;
}): (() => void) => {
    const clock = playedClock();
    const hold = answerHold({ within: how.within, keys: () => document.activeElement, nowhere: document.body, parts: { ...answerParts(how.sizes ?? (() => [how.within]), clock.now), setTimer: (run, ms) => clock.later(run, ms), clearTimer: (timer) => clock.never(timer) } });
    const got: string[] = [];
    let asked = 1;
    let up = true;
    let anew = true;
    let long = how.long;
    const draw = () => {
        how.draw(up, long, anew);
        anew = false;
        hold.drew(up ? `question ${asked}` : undefined, { ...(how.ms === undefined ? {} : { ms: how.ms }), ...(how.keys ? { keys: how.keys } : {}) });
    };
    const heard = (event: MouseEvent) => {
        const on = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-do], [data-continue], a[href]") : null;
        if (!on || !how.within.contains(on)) return;
        // (A "Continue as …" is named by its place among them: the account it names is a sample, long or short. A link, by its name in the page.)
        got.push(on.dataset.do ?? (on.dataset.continue === undefined ? on.id : `continue-${[...how.within.querySelectorAll("[data-continue]")].indexOf(on) + 1}`));
        // (A link's line stays: the browser follows the link, and the dock's page does nothing at that press.)
        if (how.stays) return;
        up = false;
        draw();
    };
    document.addEventListener("click", heard);
    draw();
    const play = window as unknown as { answerPlay?: Played };
    play.answerPlay = {
        got,
        clock,
        ms: how.ms ?? STANDING_MS,
        ask() {
            asked++;
            up = true;
            anew = true;
            draw();
        },
        draw(words) {
            if (words) long = words === "long";
            draw();
        },
    };
    return () => {
        hold.end();
        document.removeEventListener("click", heard);
        delete play.answerPlay;
    };
};
/** The live question that is up: how it is taken away. */
let answersUp: (() => void) | undefined;

/** The mock's state for the fragment `hash`, drawn under `stage` and in the page's body; a fragment that names none of them: whatever was drawn is taken away. */
export const approvalsState = (hash: string, el: El, mark: (account: string, label: string) => Node): void => {
    askedUp?.();
    askedUp = undefined;
    answersUp?.();
    answersUp = undefined;
    document.getElementById("bar")?.remove();
    document.getElementById("ask")?.remove();
    document.getElementById("role-left")?.remove();
    document.getElementById("note")?.remove();
    document.getElementById("lead")?.remove();
    const [, word, long] = /^#(host-ask|outside-ask|block-offer|apart-note|stray-line|role-left|role-approve|role-layer|role-refused|page-ask|page-ask-live)(-long)?$/.exec(hash) ?? [];
    if (!word) return;
    const asker = long ? LONG_APP : SHORT_APP;
    if (word === "page-ask" || word === "page-ask-live") {
        // (The window as the dock's page has it, index.html: the title bar is the dock's, arrive.ts `askingWords`; the body is the frame's.)
        const owner = { app: "tokens", name: long ? "The Wallet Of This Network, By Its Longest Name" : "Wallet" };
        const words = askingWords({ ...owner, asker });
        const frame = el("iframe", { title: words.title, sandbox: "allow-scripts", srcdoc: word === "page-ask-live" ? ASKED_PAGE.replace("</body>", `${LIVE}</body>`) : ASKED_PAGE });
        const header = el(
            "header",
            { tabindex: "-1" },
            el("span", { id: "ask-mark" }, mark(owner.app, owner.name)),
            el("div", { class: "grow" }, el("b", { id: "ask-app" }, words.app), el("small", { id: "ask-why" }, words.why)),
            el("button", { class: "ask-x", id: "ask-x", type: "button", "aria-label": words.close, title: words.close }, "×"),
        );
        const body = el("div", { id: "ask-body" }, frame);
        const ask = el("section", { id: "ask", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "aria-describedby": "ask-why" }, header, body);
        const clock = playedClock();
        /** What was heard of the frame, in order: its load, and what its page said. */
        const heard: { type: string; height?: unknown }[] = [];
        // (AS main.ts `ask` DOES: the frame is handed to what keeps it from the moment it is made; its load, its page's hello and what the page says of its height are said to that.)
        const hold = holdAsk({ sheet: ask, frame, holdMs: ASK_HOLD_MS, clock, pressable: () => true, bar: header, keys: () => document.activeElement, nowhere: document.body });
        frame.addEventListener("load", () => {
            hold.loaded();
            heard.push({ type: "load" });
        });
        const hear = (event: MessageEvent) => {
            const said = event.data as { dock?: unknown; type?: unknown; height?: unknown } | null;
            if (event.source !== frame.contentWindow || !said || said.dock !== 1 || typeof said.type !== "string") return;
            if (said.type === "hello") hold.greeted();
            if (said.type === "height") hold.said(said.height);
            heard.push({ type: said.type, ...(said.type === "height" ? { height: said.height } : {}) });
        };
        window.addEventListener("message", hear);
        /** How many times the keys left this page's own document and that was said (a walk waits on it). */
        const went = { times: 0 };
        // (As main.ts `keysWent`: a frame has the keys; said a task later.)
        const keysWent = () =>
            window.setTimeout(() => {
                hold.keysMoved();
                went.times++;
            }, 0);
        window.addEventListener("blur", keysWent);
        // (As main.ts `askPressed`: a press that began on the sheet's own body, and on nothing in it.)
        body.addEventListener("mousedown", (event) => void (event.target === event.currentTarget && hold.pressed(event)));
        const play = window as unknown as { askPlay?: { heard: typeof heard; went: typeof went; holdMs: number; clock: { stop(): void; pass(ms: number): void } } };
        play.askPlay = { heard, went, holdMs: ASK_HOLD_MS, clock };
        askedUp = () => {
            hold.end();
            window.removeEventListener("message", hear);
            window.removeEventListener("blur", keysWent);
            delete play.askPlay;
        };
        document.getElementById("stage")?.append(ask);
        // (As main.ts `ask`: the sheet is up, and its page is held until it has come in.)
        hold.up();
        // (As main.ts `underAsking`: the keys are on the window's title bar as it comes up.)
        return void header.focus({ preventScroll: true });
    }
    if (word === "host-ask") {
        const bar = el("div", { id: "bar" });
        document.body.append(bar);
        answersUp = played({
            within: bar,
            // (The dock's own figure for this question: main.ts `fillBar`.)
            ms: ASK_HOLD_MS,
            long: !!long,
            draw(up, wide) {
                const claimants = wide ? ["hosting-co1", "files4all", "store-it-99", "big-disks-7", "more1", "more2"] : ["hosting-co1"];
                bar.replaceChildren(...(up ? hostQuestion(el, { ...(wide ? LONG_APP : SHORT_APP), domain: wide ? "files.a-rather-long-name-of-a-host.example.org" : "files.example.org", claimants, outside: "Psibase" }) : []));
                bar.hidden = !up;
            },
        });
        return;
    }
    if (word === "outside-ask") {
        const bar = el("div", { id: "bar" });
        document.body.append(bar);
        answersUp = played({
            within: bar,
            long: !!long,
            draw(up, wide) {
                // (As main.ts `fillBar`.)
                const host = wide ? "accounts.a-rather-long-name-of-another-network.example.org" : "bridge.example.org";
                bar.replaceChildren(...(up ? outsideQuestion(el, { ...outsideWords({ ...(wide ? LONG_APP : SHORT_APP), host }), host }) : []));
                bar.hidden = !up;
            },
        });
        return;
    }
    if (word === "block-offer") {
        const bar = el("div", { id: "bar" });
        document.body.append(bar);
        answersUp = played({
            within: bar,
            long: !!long,
            draw(up, wide) {
                // (As main.ts `fillBar`: a phone has the short sentence, and its "Not now" is a close control.)
                const narrow = document.body.dataset.width === "narrow";
                bar.replaceChildren(...(up ? blockOffer(el, blockWords(wide ? LONG_APP : SHORT_APP, narrow), narrow) : []));
                bar.hidden = !up;
            },
        });
        return;
    }
    if (word === "apart-note") {
        // (As main.ts `draw`: the note hangs from under the dock's bar, over the stage, and comes down as it is shown.)
        const note = el("div", { id: "note" });
        document.getElementById("stage")?.append(note);
        answersUp = played({
            within: note,
            long: !!long,
            draw(up, wide) {
                note.replaceChildren(...(up ? partedQuestion(el, partedNote(wide ? "a-very-long-acct1" : "alice", wide ? "another-long-acct2" : "bob")) : []));
                note.hidden = !up;
            },
        });
        return;
    }
    if (word === "stray-line") {
        // (As main.ts `drawDesktop`: the line is the landing page's first, and its link is marked as the dock's page marks it.)
        const lead = el("p", { id: "lead" });
        document.getElementById("desktop")?.prepend(lead);
        answersUp = played({
            within: lead,
            long: !!long,
            stays: true,
            draw(up, wide) {
                const account = wide ? "a-rather-long-acct-1" : "coffee1";
                const words = strayWords(account, `${account}.${wide ? "a-rather-long-name-of-a-network.example.org" : "psibase.example"}`, "page");
                lead.replaceChildren(...(up ? [el("span", { id: "stray" }, words.line), opensOutside(el("a", { id: STRAY_OPEN_ID, class: "press", href: "about:blank", target: "_blank", rel: "noopener noreferrer" }, words.press ?? ""))] : []));
            },
        });
        return;
    }
    if (word === "role-left") {
        // (As main.ts `leftRole`: the notice is put over everything with the keys on its card; it goes at "OK".)
        const words = (wide: boolean) => roleLeftWords(wide ? LONG_ACCOUNT : "Larimer LLC", wide ? "a-very-long-acct1" : "alice");
        const { note, card, ok } = roleLeftNotice(el, words(!!long));
        answersUp = played({
            within: note,
            long: !!long,
            keys: { from: card, to: () => ok },
            sizes: () => [card],
            draw(up, wide, anew) {
                card.children[0].textContent = words(wide);
                if (!up) return void note.remove();
                if (!note.isConnected) document.body.append(note);
                // (Each notice that comes up has the keys on its card.)
                if (anew) card.focus({ preventScroll: true });
            },
        });
        return;
    }
    // THE WINDOW OF A SEND IN A ROLE, put together as main.ts `drawRoleAsk` puts it together: its parts once, and what
    // they say each time it is drawn (`fill`).
    const [marked, app, why] = [el("span", { id: "ask-mark" }), el("b", { id: "ask-app" }), el("small", { id: "ask-why" })];
    const header = el("header", { tabindex: "-1" }, marked, el("div", { class: "grow" }, app, why), el("button", { class: "ask-x", id: "ask-x", type: "button", "data-do": "ask-close", "aria-label": "Close" }, "×"));
    const strip = el("ol", { id: "ask-strip", "aria-label": "The steps of this send" });
    const [box, list, foot] = [el("div", { id: "ask-layer-box" }), el("div", { id: "ask-approve" }), el("div", { id: "ask-role-foot" })];
    const root = el("div", { id: "ask-role" }, box, list, foot);
    const ask = el("section", { id: "ask", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "aria-describedby": "ask-why", "data-own": "1" }, header, strip, el("div", { id: "ask-body" }), root);
    /** The words the list was last drawn with: it is drawn once for each time it is up (a redraw does not close a "Details" that was opened). */
    let listed: boolean | undefined;
    /** What the window says, with long names or short. `approving`: the dock's own sheet is up in it, with its "Approve". */
    const fill = (wide: boolean, approving: boolean) => {
        const asker = wide ? LONG_APP : SHORT_APP;
        const account = wide ? LONG_ACCOUNT : "Larimer LLC";
        const shop: Entered = { account: "larimer-llc1", name: account, level: "approve", ownedBy: "alice" };
        const nameOf = (of: string) => (of === shop.account ? account : of);
        const relay = relayStart("alice", [shop], [
            { sender: "", service: "profiles", method: "setProfile", data: "0a0b0c" },
            { sender: "", service: "tokens", method: wide ? "Approve: this one is free, and it is the dock that says so" : "credit", data: "" },
        ]) as Relay;
        const path = pathWords("alice", [shop]);
        const sheet = approvalOf(relay, nameOf);
        const refused = word === "role-refused" ? refusedBy(account, wide ? LONG_REASON : "Not on a Sunday", "page") : undefined;
        const layer = word === "role-layer" ? layerWords({ service: "auth-sig", name: "Auth Sig", forWhom: account, asker, path }) : undefined;
        marked.replaceChildren(layer ? mark("auth-sig", "Auth Sig") : mark(asker.app, asker.name));
        app.textContent = refused ? refused.title : layer ? layer.app : sheet.title;
        why.textContent = layer ? layer.why : `${path} · asked by ${namedApp(asker.app, asker.name)}`;
        strip.replaceChildren(...stripOf(relay, nameOf).map((step) => el("li", { "data-account": step.account, "data-state": step.state }, step.label)));
        root.dataset.outcome = refused ? "refused" : "";
        ask.dataset.layer = layer ? shop.account : "";
        if (layer && !box.childElementCount) box.replaceChildren(el("iframe", { id: "ask-layer", title: `auth-sig asks for ${account}`, srcdoc: LAYER_PAGE }));
        list.hidden = !approving;
        if (!approving) list.replaceChildren();
        else if (!list.childElementCount || listed !== wide) list.replaceChildren(...approvalBody(el, sheet));
        listed = approving ? wide : undefined;
        foot.replaceChildren(
            ...(refused?.said ? [refusalSaid(el, refused.said)] : []),
            el(
                "div",
                { class: "row" },
                ...(approving ? [approveAnswer(el, sheet.approve)] : []),
                el("button", { class: `press${refused ? "" : " quiet"}`, type: "button", "data-do": "ask-close", id: "ask-role-close" }, refused ? "Close" : sheet.cancel),
                ...(refused ? [el("button", { class: "press quiet", type: "button", id: "ask-role-page" }, `See ${account}'s page`)] : []),
            ),
        );
    };
    document.getElementById("stage")?.append(ask);
    if (word !== "role-approve") return fill(!!long, false);
    // THE DOCK'S OWN SHEET, LIVE: "Approve" is its one answer. As main.ts has it: the window comes up with the keys on
    // its title bar (`underAsking`), the keys go to "Approve" when its first hold ends, and the window comes down at
    // "Approve" (here; in the dock's page the send goes on in it) and at "Cancel" or its close.
    answersUp = played({
        within: ask,
        long: !!long,
        keys: { from: header, to: () => document.getElementById(ROLE_APPROVE_ID) },
        sizes: () => [root],
        draw(up, wide) {
            const comes = up && (ask.hidden || !list.childElementCount);
            ask.hidden = !up;
            fill(wide, up);
            if (comes) header.focus({ preventScroll: true });
        },
    });
};
