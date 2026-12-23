// HOME · THE MOCK'S PICTURES OF WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (launcher-mock.tsx; approvals.ts): the
// question about a host for an app's files, in the dock's bar, and the window of a send in a role in its three
// states (the dock's own sheet; a layer's own page; refused). Drawn with Home's own style sheets, by the builders
// Home's page draws them with, on sample words. PICTURES: a press on them does nothing here, and the window's
// frame is put together here as main.ts `drawRoleAsk` puts it together (its title bar, strip and foot are the page's).
// BUT THE QUESTION ABOUT A HOST TAKES ITS ANSWER AS IN HOME: for a moment after it appears its two answers are held
// (off, and drawn so), they come on by themselves, and the first press then is taken: by the rule and the builder
// Home's page has (hold.ts; hosts-core.ts `questionStep`; approvals.ts `hostQuestion`), wired here as main.ts
// `askHost` and `answerHost` wire them. What was answered is kept for a walk (`data-host-answered` on the page), and
// the bar goes.
//
// THE STATES (a fragment of the address; each with `-long` for long names and long words):
//   #host-ask        an app asks for a host for its files
//   #role-approve    a send in a role: the dock's own sheet, before a key is used
//   #role-layer      a send in a role: the page of the account's own sign-in service is up
//   #role-refused    a send in a role that the account's service refused, with the reason it gave
import { HOST_NO, HOST_YES, approvalBody, hostQuestion, layerWords, refusalSaid, refusedBy } from "./approvals";
import { namedApp } from "./arrive";
import { afterHold, held, holdLeft, inAWhile } from "./hold";
import { questionStep } from "./hosts-core";
import { type Entered, type Relay, approvalOf, pathWords, relayStart, stripOf } from "./roles-core";
import "./roles.css";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** How long the question about a host takes no answer after it appears: as long as in Home (main.ts `ASK_HOLD_MS`). And who it is put to. */
const HOLD_MS = 1200;
const ME = "alice";
const LONG_APP = { app: "a-very-long-acct1", name: "The Longest Name An App's Listing Can Have, Give Or Take" };
const LONG_ACCOUNT = "The Amalgamated Union of Longshore Workers, Local 2026";
const LONG_REASON = "We do not send on a Sunday, nor on any day on which fewer than three of the five of us have read what is to be sent; ask again on Monday, and bring the minutes of the meeting with you. Thank you all the same.";
/** The page of an account's own sign-in service, as a sample: its own words and its own press, in its own frame. */
const LAYER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 12px">Two of three owners must approve what Larimer LLC sends.</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Propose to the owners</button></body>`;

/** The mock's state for the fragment `hash`, drawn under `stage` and in the page's body; a fragment that names none of them: whatever was drawn is taken away. */
export const approvalsState = (hash: string, el: El, mark: (account: string, label: string) => Node): void => {
    document.getElementById("bar")?.remove();
    document.getElementById("ask")?.remove();
    const [, word, long] = /^#(host-ask|role-approve|role-layer|role-refused)(-long)?$/.exec(hash) ?? [];
    if (!word) return;
    const asker = long ? LONG_APP : { app: "psitube", name: "PsiTube Video" };
    if (word === "host-ask") {
        const claimants = long ? ["hosting-co1", "files4all", "store-it-99", "big-disks-7", "more1", "more2"] : ["hosting-co1"];
        const asked = { as: ME, since: performance.now() };
        const bar = el("div", { id: "bar" });
        const fill = () => bar.replaceChildren(...hostQuestion(el, { ...asker, domain: long ? "files.a-rather-long-name-of-a-host.example.org" : "files.example.org", claimants, outside: "Psibase" }, held(asked.since, performance.now(), HOLD_MS)));
        fill();
        afterHold(() => holdLeft(asked.since, performance.now(), HOLD_MS), inAWhile, fill);
        bar.addEventListener("click", (event) => {
            const does = event.target instanceof Element ? event.target.closest<HTMLElement>("[data-do]")?.dataset.do : undefined;
            if ((does !== HOST_YES && does !== HOST_NO) || questionStep(asked, { press: true, who: ME, now: performance.now(), holdMs: HOLD_MS }) !== "answer") return;
            document.documentElement.dataset.hostAnswered = JSON.stringify([...(JSON.parse(document.documentElement.dataset.hostAnswered ?? "[]") as string[]), does]);
            bar.remove();
        });
        return void document.body.append(bar);
    }
    const account = long ? LONG_ACCOUNT : "Larimer LLC";
    const shop: Entered = { account: "larimer-llc1", name: account, level: "approve", ownedBy: "alice" };
    const nameOf = (of: string) => (of === shop.account ? account : of);
    const relay = relayStart("alice", [shop], [
        { sender: "", service: "profiles", method: "setProfile", data: "0a0b0c" },
        { sender: "", service: "tokens", method: long ? "Approve: this one is free, and it is the dock that says so" : "credit", data: "" },
    ]) as Relay;
    const path = pathWords("alice", [shop]);
    const askedBy = `${path} · asked by ${namedApp(asker.app, asker.name)}`;
    const sheet = approvalOf(relay, nameOf);
    const refused = word === "role-refused" ? refusedBy(account, long ? LONG_REASON : "Not on a Sunday", "page") : undefined;
    const layer = word === "role-layer" ? layerWords({ service: "auth-sig", name: "Auth Sig", forWhom: account, asker, path }) : undefined;
    const row = el("div", { class: "row" });
    if (word === "role-approve") row.append(el("button", { class: "press", type: "button", id: "ask-role-approve" }, sheet.approve));
    row.append(el("button", { class: `press${refused ? "" : " quiet"}`, type: "button", id: "ask-role-close" }, refused ? "Close" : sheet.cancel));
    if (refused) row.append(el("button", { class: "press quiet", type: "button", id: "ask-role-page" }, `See ${account}'s page`));
    const ask = el(
        "section",
        { id: "ask", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "aria-describedby": "ask-why", "data-own": "1", "data-layer": layer ? shop.account : "" },
        el(
            "header",
            { tabindex: "-1" },
            el("span", { id: "ask-mark" }, layer ? mark("auth-sig", "Auth Sig") : mark(asker.app, asker.name)),
            el("div", { class: "grow" }, el("b", { id: "ask-app" }, refused ? refused.title : layer ? layer.app : sheet.title), el("small", { id: "ask-why" }, layer ? layer.why : askedBy)),
            el("button", { class: "ask-x", id: "ask-x", type: "button", "aria-label": "Close" }, "×"),
        ),
        el("ol", { id: "ask-strip", "aria-label": "The steps of this send" }, ...stripOf(relay, nameOf).map((step) => el("li", { "data-account": step.account, "data-state": step.state }, step.label))),
        el("div", { id: "ask-body" }),
        el(
            "div",
            { id: "ask-role", "data-outcome": refused ? "refused" : "" },
            el("div", { id: "ask-layer-box" }, ...(layer ? [el("iframe", { id: "ask-layer", title: `auth-sig asks for ${account}`, srcdoc: LAYER_PAGE })] : [])),
            el("div", { id: "ask-approve", ...(word === "role-approve" ? {} : { hidden: "" }) }, ...(word === "role-approve" ? approvalBody(el, sheet) : [])),
            el("div", { id: "ask-role-foot" }, ...(refused?.said ? [refusalSaid(el, refused.said)] : []), row),
        ),
    );
    document.getElementById("stage")?.append(ask);
};
