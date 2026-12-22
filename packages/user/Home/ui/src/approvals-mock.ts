// HOME · THE MOCK'S PICTURES OF WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (launcher-mock.tsx; approvals.ts): the
// question about a host for an app's files, in the dock's bar, and the window of a send in a role in its
// states (the dock's own sheet, on each road a send can take; a layer's own page; refused). Drawn with Home's own style sheets, by the builders
// Home's page draws them with, on sample words. PICTURES: a press on them does nothing here, and the window's
// frame is put together here as main.ts `drawRoleAsk` puts it together (its title bar, strip and foot are the page's).
//
// THE STATES (a fragment of the address; each with `-long` for long names and long words):
//   #host-ask        an app asks for a host for its files
//   #role-approve          a send in a role: the dock's own sheet, before a key is used. THE ACCOUNT IN USE ITSELF
//                          SENDS (its service answered keys: one person's approval is enough)
//   #role-approve-person   the same sheet where THE PERSON SENDS FOR IT (its service answered an action of its own
//                          for the person: what is asked may wait there for more approvals)
//   #role-approve-rung     the same sheet where AN ACCOUNT BETWEEN SENDS FOR IT (the account in use was entered
//                          through another, and that one's service answered keys)
//   #role-layer      a send in a role: the page of the account's own sign-in service is up
//   #role-refused    a send in a role that the account's service refused, with the reason it gave (Close alone)
//   #role-out-of-fuel      a send as the account in use that the node refused because that account, which pays for
//                          it, is out of fuel: the dock's plain line, and the way to the account's page
import { approvalBody, hostQuestion, layerWords, refusalSaid, refusedBy, refusedPlainly } from "./approvals";
import { namedApp } from "./arrive";
import { type Entered, type Relay, OUT_OF_FUEL, approvalOf, notSentWords, pathWords, relayOn, relayStart, stripOf } from "./roles-core";
import "./roles.css";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

const LONG_APP = { app: "a-very-long-acct1", name: "The Longest Name An App's Listing Can Have, Give Or Take" };
const LONG_ACCOUNT = "The Amalgamated Union of Longshore Workers, Local 2026";
const LONG_REASON = "We do not send on a Sunday, nor on any day on which fewer than three of the five of us have read what is to be sent; ask again on Monday, and bring the minutes of the meeting with you. Thank you all the same.";
/** The page of an account's own sign-in service, as a sample: its own words and its own press, in its own frame. */
const LAYER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 12px">Two of three owners must approve what Larimer LLC sends.</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Propose to the owners</button></body>`;

/** The mock's state for the fragment `hash`, drawn under `stage` and in the page's body; a fragment that names none of them: whatever was drawn is taken away. */
export const approvalsState = (hash: string, el: El, mark: (account: string, label: string) => Node): void => {
    document.getElementById("bar")?.remove();
    document.getElementById("ask")?.remove();
    const [, word, long] = /^#(host-ask|role-approve|role-approve-person|role-approve-rung|role-layer|role-refused|role-out-of-fuel)(-long)?$/.exec(hash) ?? [];
    if (!word) return;
    /** The dock's own sheet is up: on which road (who sends what "Approve" signs). */
    const road = word === "role-approve" ? "account" : word === "role-approve-person" ? "person" : word === "role-approve-rung" ? "rung" : undefined;
    const asker = long ? LONG_APP : { app: "psitube", name: "PsiTube Video" };
    if (word === "host-ask") {
        const claimants = long ? ["hosting-co1", "files4all", "store-it-99", "big-disks-7", "more1", "more2"] : ["hosting-co1"];
        const bar = el("div", { id: "bar" }, ...hostQuestion(el, { ...asker, domain: long ? "files.a-rather-long-name-of-a-host.example.org" : "files.example.org", claimants, outside: "Psibase" }, false));
        return void document.body.append(bar);
    }
    const account = long ? LONG_ACCOUNT : "Larimer LLC";
    const shop: Entered = { account: "larimer-llc1", name: account, level: "approve", ownedBy: "alice" };
    // (An account between: the one in use was entered through it.)
    const between: Entered = { account: "larimer-hold1", name: long ? "Larimer Family Holdings of the Blue Ridge, Limited" : "Larimer Holdings", level: "approve" };
    const entered = road === "rung" ? [between, shop] : [shop];
    const nameOf = (of: string) => (of === shop.account ? account : of === between.account ? between.name : of);
    const asked = relayStart("alice", entered, [
        { sender: "", service: "profiles", method: "setProfile", data: "0a0b0c" },
        { sender: "", service: "tokens", method: long ? "Approve: this one is free, and it is the dock that says so" : "credit", data: "" },
    ]) as Relay;
    // (Where another than the account in use sends: its service answered one action of its own for the next on the path, and the turn went on.)
    const relay = road === "person" || road === "rung" ? (relayOn(asked, [{ sender: "", service: "auth-multi", method: "propose", data: "0a0b" }]) as Relay) : asked;
    const path = pathWords("alice", entered);
    const askedBy = `${path} · asked by ${namedApp(asker.app, asker.name)}`;
    const sheet = approvalOf(relay, nameOf);
    // (OUT OF FUEL: what the frame's failure with that code is made into, as main.ts makes it; the account in use itself sent.)
    const refused =
        word === "role-refused"
            ? refusedBy(account, long ? LONG_REASON : "Not on a Sunday", "page")
            : word === "role-out-of-fuel"
              ? refusedPlainly(notSentWords({ code: OUT_OF_FUEL }, shop.account, shop.account, nameOf))
              : undefined;
    // (THE WAY TO THE ACCOUNT'S PAGE is drawn where main.ts draws it, `refuse(…, true)`: after a send that went out
    // and was not sent. Not where the account's own service said no: its reason is the answer, and Close the one press.)
    const toPage = word === "role-out-of-fuel";
    const layer = word === "role-layer" ? layerWords({ service: "auth-sig", name: "Auth Sig", forWhom: account, asker, path }) : undefined;
    const row = el("div", { class: "row" });
    if (road) row.append(el("button", { class: "press", type: "button", id: "ask-role-approve" }, sheet.approve));
    row.append(el("button", { class: `press${refused ? "" : " quiet"}`, type: "button", id: "ask-role-close" }, refused ? "Close" : sheet.cancel));
    if (refused && toPage) row.append(el("button", { class: "press quiet", type: "button", id: "ask-role-page" }, `See ${account}'s page`));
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
            el("div", { id: "ask-approve", ...(road ? {} : { hidden: "" }) }, ...(road ? approvalBody(el, sheet) : [])),
            el("div", { id: "ask-role-foot" }, ...(refused?.said ? [refusalSaid(el, refused.said)] : []), row),
        ),
    );
    document.getElementById("stage")?.append(ask);
};
