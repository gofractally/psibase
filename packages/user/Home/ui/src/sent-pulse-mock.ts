// HOME · THE MOCK'S PICTURE OF A TRANSACTION GOING OUT (launcher-mock.tsx): the account button's pulse, by Home's own
// code and Home's own style sheets. The button is drawn as Home's page draws it (main.ts `fillTop`: its children are
// made anew at each draw, the button itself never), the pulse is Home's own (sent-pulse.ts) bound to that button,
// and what starts it is Home's own listener (sent-heard.ts) hearing the word as a frame of the supervisor's says it:
// a `message` to this page from the supervisor's origin. Here that origin is a name the mock made up, and the word
// is said by the strip's own presses, which are the mock's and not Home's:
//   "Send"             a transaction is handed to the network
//   "Background send"  one with nobody at the page for it
//   "2 sends"          two in one task
//   "Redraw"           the bar's draw: the button's children are made anew
// The line that says it to a person who cannot see the bar is Home's `#sent-said`, made here as Home's page has it.
//
// THE STATES (a fragment of the address):
//   #sent        the sample's account, as itself
//   #sent-role   the same person acting as another account: the button says the path
import { dummy } from "./hooks-dummy";
import { barOf, type RolePath } from "./roles-core";
import "./roles.css";
import { SENT_WORD, sentListener } from "./sent-heard";
import { sentPulse } from "./sent-pulse";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
type Mark = (account: string, label: string, cls?: string) => Node;

/** The origin the mock's supervisor would have: a made-up name, as nothing here is a frame. */
const SUPERVISOR = "https://supervisor.mock.example";
/** The role of the second state: one account entered, at the level that approves. */
const ROLE: RolePath = [{ account: "bakery5", name: "Corner Bakery", level: "approve" }];
const PRESSES: [id: string, label: string][] = [
    ["mock-sent", "Send"],
    ["mock-sent-bg", "Background send"],
    ["mock-sent-two", "2 sends"],
    ["mock-sent-redraw", "Redraw"],
];

/** The pulse of the button it is bound to just now (the mock's bar makes its button anew when the sample's account changes). */
let bound: { on: HTMLElement; pulse: ReturnType<typeof sentPulse> } | undefined;
let heard = false;

/** The button's children, made anew, as Home's page makes them: the account's own, or a role's path with its level. */
const drawMe = (me: HTMLElement, el: El, mark: Mark, path: RolePath) => {
    const who = dummy.data.account;
    const role = barOf(who, path);
    document.body.dataset.role = role ? "1" : "";
    me.classList.toggle("path", !!role);
    if (!role) {
        delete me.dataset.level;
        me.setAttribute("aria-label", `Your account: ${who}`);
        return me.replaceChildren(mark(who, who, "avatar"), el("span", { class: "who" }, el("span", { class: "acct" }, `@${who}`)), el("span", { class: "ava" }, mark(who, who, "avatar")), el("span", { class: "caret", "aria-hidden": "true" }, "▾"));
    }
    me.dataset.level = role.level;
    me.setAttribute("aria-label", role.label);
    me.replaceChildren(
        el(
            "span",
            { class: "crumbs" },
            ...role.crumbs.flatMap((c, i) => [
                ...(i ? [el("span", { class: "sep", "aria-hidden": "true" }, "›")] : []),
                "gap" in c ? el("span", { class: "crumb gap" }, "…") : el("span", { class: `crumb${c.last ? " last" : ""}` }, mark(c.account, c.label, c.person ? "avatar" : "mark role"), el("span", {}, c.label)),
            ]),
        ),
        el("span", { class: "deep" }, mark(path[path.length - 1].account, role.deepest, "mark role"), el("b", {}, role.deepest), el("i", {}, `·${role.depth}`)),
        el("span", { class: `lvl ${role.level}`, id: "role-level" }, role.chip),
        el("span", { class: "caret", "aria-hidden": "true" }, "▾"),
    );
};

/** The mock's state for the fragment `hash`: the button as the state has it, the strip's presses and the spoken line; a fragment that names neither state: all of that is taken away. */
export const sentPulseState = (hash: string, el: El, mark: Mark): void => {
    const state = /^#sent(-role)?$/.exec(hash);
    const me = document.getElementById("me");
    for (const [id] of PRESSES) document.getElementById(id)?.remove();
    bound?.pulse.clear();
    if (!state || !me) {
        // (The button is the account's own again, where a role's path was drawn on it.)
        if (me?.classList.contains("path")) drawMe(me, el, mark, []);
        document.getElementById("sent-said")?.remove();
        return;
    }
    const path = state[1] ? ROLE : [];
    drawMe(me, el, mark, path);
    // (Home's page has the line in its markup, after the stage: index.html.)
    if (!document.getElementById("sent-said")) document.body.append(el("p", { id: "sent-said", role: "status" }));
    /** The spoken line is given its words, where the state that has the line is up. */
    const speak = (words: string) => {
        const line = document.getElementById("sent-said");
        if (line) line.textContent = words;
    };
    if (bound?.on !== me) bound = { on: me, pulse: sentPulse({ on: me, who: () => dummy.data.account, apart: () => false, say: speak }) };
    // (Home's listener, once: what it hears goes to the pulse of the button that is there.)
    if (!heard) window.addEventListener("message", sentListener(() => SUPERVISOR, { sent: (background) => bound?.pulse.sent(background) }));
    heard = true;
    /** The word, as a frame of the supervisor's posts it to the page at the top. */
    const say = (background: boolean) => window.dispatchEvent(new MessageEvent("message", { data: background ? { type: SENT_WORD, background: true } : { type: SENT_WORD }, origin: SUPERVISOR }));
    const does: Record<string, () => void> = {
        "mock-sent": () => say(false),
        "mock-sent-bg": () => say(true),
        // (Pressed during a pulse that has been drawn, the second of them sets the value that pulse had: the cancel
        // of that pulse is then told while its own value is the one in use again.)
        "mock-sent-two": () => {
            say(false);
            say(false);
        },
        "mock-sent-redraw": () => drawMe(me, el, mark, path),
    };
    const strip = document.getElementById("mock-foot");
    const before = strip?.querySelector(".grow") ?? null;
    for (const [id, label] of PRESSES) {
        const press = el("button", { id, type: "button" }, label);
        press.addEventListener("click", does[id]);
        strip?.insertBefore(press, before);
    }
};
