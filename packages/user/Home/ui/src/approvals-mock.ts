// HOME · THE MOCK'S PICTURES OF WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (launcher-mock.tsx; approvals.ts): the
// question about a host for an app's files, in the dock's bar, and the window of a send in a role in its three
// states (the dock's own sheet; a layer's own page; refused). Drawn with Home's own style sheets, by the builders
// Home's page draws them with, on sample words. PICTURES: a press on them does nothing here, and the window's
// frame is put together here as main.ts `drawRoleAsk` puts it together (its title bar, strip and foot are the page's).
//
// AND THE BAR TOGETHER WITH A REQUEST WINDOW (issue 3421): a window of another app's own page is up (index.html
// `#ask`, main.ts `drawAsking`), and the bar says one of its lines at the same time. Where the bar stands then is the
// page's own rule, asked as the page asks it (approvals.ts `barPlace`, `putBar`).
//
// THE STATES (a fragment of the address; each with `-long` for long names and long words):
//   #host-ask        an app asks for a host for its files
//   #role-approve    a send in a role: the dock's own sheet, before a key is used
//   #role-added      a send in a role that another app's plugin added an action to: the dock's own sheet, with the
//                    dock's line of who added it under that action (the second of two)
//   #role-layer      a send in a role: the page of the account's own sign-in service is up
//   #role-refused    a send in a role that the account's service refused, with the reason it gave
//   #bar-block       a request window, and the bar offers to block the app that asked again at once
//   #bar-host        a request window, and the bar asks about a host for an app's files
//   #bar-refused     a request window, and the bar says an approval was refused (`-long`: that Home could not check)
import { type HostAsked, approvalBody, barPlace, blockOffer, hostQuestion, layerWords, putBar, refusalSaid, refusedBy, refusedLine } from "./approvals";
import { askingWords, blockWords, namedApp, refusedWords } from "./arrive";
import { type Entered, type Relay, approvalOf, pathWords, relayStart, stripOf } from "./roles-core";
import { STORE_APP, storePage } from "./store";
import "./roles.css";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

const LONG_APP = { app: "a-very-long-acct1", name: "The Longest Name An App's Listing Can Have, Give Or Take" };
const LONG_OWNER = { app: "another-long-acct2", name: "Another Name As Long As A Listing's Name Is Let To Be" };
const LONG_ACCOUNT = "The Amalgamated Union of Longshore Workers, Local 2026";
/** The app whose plugin added an action to a send (`#role-added`): its account, and its listing's name. */
const ADDER = { app: "accounts", name: "Accounts" };
const LONG_ADDER = { app: "another-long-a2", name: "Another App Whose Listing Has A Very Long Name Indeed, More Or Less" };
const LONG_REASON = "We do not send on a Sunday, nor on any day on which fewer than three of the five of us have read what is to be sent; ask again on Monday, and bring the minutes of the meeting with you. Thank you all the same.";
/** The page of an account's own sign-in service, as a sample: its own words and its own press, in its own frame. */
const LAYER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 12px">Two of three owners must approve what Larimer LLC sends.</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Propose to the owners</button></body>`;
/** The owning app's own page in a request window, as a sample: its own words and its own press, in its own frame. */
const OWNER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 12px">Let PsiTube Video send up to 5 tokens a day for you?</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Approve</button></body>`;

/** The mock's state for the fragment `hash`, drawn under `stage` and in the page's body; a fragment that names none of them: whatever was drawn is taken away. */
export const approvalsState = (hash: string, el: El, mark: (account: string, label: string) => Node): void => {
    document.getElementById("bar")?.remove();
    document.getElementById("ask")?.remove();
    const [, state, long] = /^#(host-ask|role-approve|role-added|role-layer|role-refused|bar-block|bar-host|bar-refused)(-long)?$/.exec(hash) ?? [];
    // (`#role-added` is the dock's own sheet, as `#role-approve` is: what differs is the send it is drawn for.)
    const word = state === "role-added" ? "role-approve" : state;
    if (!word) return;
    const asker = long ? LONG_APP : { app: "psitube", name: "PsiTube Video" };
    const hostAsked: HostAsked = { ...asker, domain: long ? "files.a-rather-long-name-of-a-host.example.org" : "files.example.org", claimants: long ? ["hosting-co1", "files4all", "store-it-99", "big-disks-7", "more1", "more2"] : ["hosting-co1"], outside: "Psibase" };
    if (word === "host-ask") {
        const bar = el("div", { id: "bar" }, ...hostQuestion(el, hostAsked, false));
        return void document.body.append(bar);
    }
    if (word === "bar-block" || word === "bar-host" || word === "bar-refused") {
        // A REQUEST WINDOW (the dock's head: who wants to act through whom, why, and the "×"; under it the owning app's own page) ...
        const owner = long ? LONG_OWNER : { app: "tokens", name: "Token Wallet" };
        const words = askingWords({ ...owner, asker });
        const ask = el(
            "section",
            { id: "ask", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "aria-describedby": "ask-why" },
            el(
                "header",
                { tabindex: "-1" },
                el("span", { id: "ask-mark" }, mark(owner.app, owner.name)),
                el("div", { class: "grow" }, el("b", { id: "ask-app" }, words.app), el("small", { id: "ask-why" }, words.why)),
                el("button", { class: "ask-x", id: "ask-x", type: "button", "aria-label": words.close, title: words.close }, "×"),
            ),
            el("div", { id: "ask-body" }, el("iframe", { title: words.title, srcdoc: OWNER_PAGE })),
        );
        document.getElementById("stage")?.append(ask);
        // ... AND THE BAR'S LINE WITH IT. (An approval that was refused: of an app the store lists, with the press to its
        // page there; with long words, the line where Home could not check, which has no such press.)
        const narrow = document.body.dataset.width === "narrow";
        const missing = long ? { app: "one-more-long-acct3", name: "One More Name Of That Length, For The App That Was Asked" } : { app: "chainmail", name: "Chain Mail" };
        const line =
            word === "bar-block"
                ? blockOffer(el, blockWords(asker, narrow), narrow)
                : word === "bar-host"
                  ? hostQuestion(el, hostAsked, false)
                  : refusedLine(el, refusedWords({ ...missing, asker, listed: true, ...(long ? { unchecked: true } : {}) }), { app: STORE_APP, path: storePage(missing.app) });
        // (WHERE THE BAR STANDS is asked as the page asks it, main.ts `fillBar`: a window is up.)
        return void putBar(el("div", { id: "bar" }, ...line), barPlace(true), { window: { in: ask, before: ask.querySelector<HTMLElement>("header") }, body: { in: document.body, before: null } });
    }
    const account = long ? LONG_ACCOUNT : "Larimer LLC";
    const shop: Entered = { account: "larimer-llc1", name: account, level: "approve", ownedBy: "alice" };
    const nameOf = (of: string) => (of === shop.account ? account : of);
    const adder = long ? LONG_ADDER : ADDER;
    const relay = relayStart(
        "alice",
        [shop],
        state === "role-added"
            ? [
                  { sender: "", service: asker.app, method: "publish", data: "0a0b0c" },
                  { sender: "", service: "setcode", method: long ? "Approve: this one is free, and it is the dock that says so" : "setEntry", data: "0d0e0f", added: adder.app },
              ]
            : [
                  { sender: "", service: "profiles", method: "setProfile", data: "0a0b0c" },
                  { sender: "", service: "tokens", method: long ? "Approve: this one is free, and it is the dock that says so" : "credit", data: "" },
              ],
    ) as Relay;
    const path = pathWords("alice", [shop]);
    const askedBy = `${path} · asked by ${namedApp(asker.app, asker.name)}`;
    // (An app is named in the dock's line as Home's page names one: main.ts hands `approvalOf` the same.)
    const sheet = approvalOf(relay, nameOf, (app) => namedApp(app, app === adder.app ? adder.name : ""));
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
