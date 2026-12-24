// HOME · THE MOCK'S PICTURE OF AN APP THAT ASKED AGAIN AT ONCE (launcher-mock.tsx): the window of an approval with
// the owning app's own page in it, and the dock's small bar that offers to block the app that asked. Drawn with
// Home's own style sheet, on sample words: the window as index.html has it and main.ts `drawAsking` fills it, the bar
// as main.ts `fillBar` fills it for an offer, and the bar's room over the window kept by what keeps it in Home
// (bar-room.ts).
//
// THE STATES (a fragment of the address):
//   #second-ask        @ex asked for a second approval through @tokens at once
//   #second-ask-long   the same with long names, and a page of the owning app's that is taller than the stage
//   #second-ask-keen   the same as the first, and the owning app's page puts the keyboard on its own "Approve" as it
//                      loads (a page may: the dock does not choose where a page's keyboard stands)
//
// THE WINDOW COMES UP HELD, AS IN HOME (main.ts `ask`): its page's frame is held from before the page is loaded until
// `HOLD_MS` after (hold.ts `holdFrame`), and the keyboard is the page's when that is over.
//
// A PICTURE, BUT FOR TWO PRESSES: the bar's "Not now" takes the bar away, as it does in Home; the window then stands
// where it stands without a bar, and takes no press for a moment (`HOLD_MS`): its own close is off meanwhile, by
// what turns it off in Home (bar-room.ts). And the window's close takes the window away, as it does in Home; how
// often it was pressed is kept for a walk (`data-closed` on the page). THE BAR COMES AGAIN, the window up, when
// the page is told the app asked once more (the event `mock-asks-again`: an app's doing, as in Home, and no press
// of the person's). The page in the window is a sample of an app's own: it says how tall it is, as an app's page
// under the dock does, and the window's body is made that tall (ask-sheet.ts).
//
// THE PAGE'S OWN TWO ANSWERS ANSWER NOTHING, AND WHAT REACHED THE PAGE IS KEPT FOR A WALK: each press of one of them
// and each key the page was given is written on this page as it happens (`data-page-pressed`: the answers pressed,
// in order; `data-page-keys`: how many keys), and how often the keyboard came to stand on the page's "Approve"
// (`data-page-took`). While the window is moved its frame is held by what holds it in Home (hold.ts `holdFrame`,
// from bar-room.ts): no press and no key reaches the page.
import { askingWords, blockWords } from "./arrive";
import { sheetHeight } from "./ask-sheet";
import { barRoom, inPage } from "./bar-room";
import { afterHold, holdFrame, holdLeft, inAWhile, inOwnPage } from "./hold";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** How long the window takes no press after it was moved: as long as in Home (main.ts `ASK_HOLD_MS`). */
const HOLD_MS = 1200;
const SHORT = { asker: { app: "ex", name: "Exchange" }, owner: { app: "tokens", name: "Wallet" } };
const LONG = { asker: { app: "a-very-long-acct1", name: "The Longest Name An App's Listing Can Have, Give Or Take" }, owner: { app: "another-long-acct2", name: "Another App Whose Listing Has A Name That Goes On And On" } };
/** Where what reached the sample page is kept, on the page it is framed in. */
const [PRESSED, KEYS, TOOK] = ["pagePressed", "pageKeys", "pageTook"];
/**
 * What the sample page does by itself: it writes each press of an answer, each key it is given, and each time the
 * keyboard comes to stand on its "Approve", on the page it is framed in, AS IT HAPPENS (the sample is of this
 * page's own origin; nothing is told later, so that what a walk reads after a key is all that the key did). And
 * (`keen`) it puts the keyboard on its own "Approve" as it loads.
 */
const pageDoes = (keen: boolean) =>
    `<script>(() => {` +
    `const approve = document.getElementById("approve");` +
    `const kept = parent.document.documentElement.dataset;` +
    `for (const id of ["approve", "deny"]) document.getElementById(id).addEventListener("click", () => { kept.${PRESSED} = JSON.stringify([...JSON.parse(kept.${PRESSED} ?? "[]"), id]); });` +
    `addEventListener("keydown", () => { kept.${KEYS} = String(Number(kept.${KEYS} ?? "0") + 1); });` +
    `approve.addEventListener("focus", () => { kept.${TOOK} = String(Number(kept.${TOOK} ?? "0") + 1); });` +
    (keen ? `approve.focus();` : ``) +
    `})();</script>`;
/** The owning app's own page, as a sample: what is asked, and its own two answers at its foot. `more`: so many lines of small print over them. `keen`: it puts the keyboard on its own "Approve" as it loads. */
const pageOf = (asker: string, more: number, keen = false) =>
    `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:15px/1.45 system-ui,sans-serif">` +
    `<p style="margin:0 0 10px"><b>@${asker}</b> asks to take tokens from your balance.</p>` +
    `<p style="margin:0 0 4px">Amount: <b>12.5000 PSI</b></p><p style="margin:0 0 4px">To: <b>@${asker}</b></p><p style="margin:0 0 14px">Memo: deposit</p>` +
    `<p style="margin:0 0 14px;opacity:.75">Approve only what you started yourself.</p>` +
    Array.from({ length: more }, (_, n) => `<p style="margin:0 0 10px;opacity:.75">Line ${n + 1} of the small print of this sample.</p>`).join("") +
    `<div style="display:flex;gap:10px"><button id="approve" type="button" style="flex:1;min-height:44px;border-radius:10px;border:0;background:#2563eb;color:#fff;font:inherit;font-weight:600">Approve</button>` +
    `<button id="deny" type="button" style="flex:1;min-height:44px;border-radius:10px;border:1px solid #8a93a5;background:none;color:inherit;font:inherit">Don't allow</button></div>` +
    pageDoes(keen) +
    `</body>`;

/** The state the address's fragment names is drawn, now and whenever the fragment changes (after the page's own states were: launcher-mock.tsx `toState` takes the pictures of before away). */
export const secondAsk = (el: El, mark: (account: string, label: string) => Node): void => {
    const draw = () => {
        const named = /^#second-ask(-long|-keen)?$/.exec(location.hash);
        if (!named) return;
        const long = named[1] === "-long";
        const { asker, owner } = long ? LONG : SHORT;
        const words = askingWords({ app: owner.app, name: owner.name, asker });
        const frame = el("iframe", { title: words.title, srcdoc: pageOf(asker.app, long ? 40 : 0, named[1] === "-keen") });
        // (Nothing has reached this window's page yet.)
        document.documentElement.dataset[PRESSED] = "[]";
        document.documentElement.dataset[KEYS] = "0";
        document.documentElement.dataset[TOOK] = "0";
        const close = el("button", { class: "ask-x", id: "ask-x", type: "button", "aria-label": words.close, title: words.close }, "×");
        const head = el(
            "header",
            { tabindex: "-1" },
            el("span", { id: "ask-mark" }, mark(owner.app, owner.name)),
            el("div", { class: "grow" }, el("b", { id: "ask-app" }, words.app), el("small", { id: "ask-why" }, words.why)),
            close,
        );
        const ask = el("section", { id: "ask", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "aria-describedby": "ask-why" }, head, el("div", { id: "ask-body" }, frame));
        // (HELD AS IT COMES UP, from before its page is loaded: main.ts `ask`. The keyboard is kept on the title bar.)
        const letGo = holdFrame(frame, head, inOwnPage, true);
        close.addEventListener("click", () => {
            document.documentElement.dataset.closed = String(Number(document.documentElement.dataset.closed ?? "0") + 1);
            ask.remove();
        });
        // (HOW TALL THE PAGE IS, said once it is read: main.ts takes it from the page's `height` message.)
        frame.addEventListener("load", () => {
            const tall = sheetHeight(frame.contentDocument?.documentElement.scrollHeight);
            if (tall !== undefined) ask.style.setProperty("--ask-h", `${tall}px`);
            frame.dataset.sized = "1";
            // (Over by the one rule of the dock's holds, so long after the page was loaded.)
            const since = performance.now();
            afterHold(() => holdLeft(since, performance.now(), HOLD_MS), inAWhile, () => letGo());
        });
        const narrow = document.body.dataset.width === "narrow";
        const offer = blockWords(asker, narrow);
        const no = narrow ? el("button", { class: "bar-x", type: "button", "data-do": "block-no", "aria-label": offer.no, title: offer.no }, "×") : el("button", { class: "press quiet", type: "button", "data-do": "block-no" }, offer.no);
        const bar = el("div", { id: "bar" }, el("span", { class: "grow", id: "block-offer" }, el("b", {}, offer.said), " ", offer.then), el("button", { class: "press", type: "button", "data-do": "block-yes" }, offer.block), no);
        no.addEventListener("click", () => {
            bar.hidden = true;
        });
        document.getElementById("stage")?.append(ask);
        document.body.append(bar);
        barRoom(bar, ask, HOLD_MS, inPage);
    };
    window.addEventListener("hashchange", draw);
    window.addEventListener("mock-asks-again", () => {
        const bar = document.getElementById("bar");
        if (bar && document.getElementById("block-offer")) bar.hidden = false;
    });
    draw();
};
