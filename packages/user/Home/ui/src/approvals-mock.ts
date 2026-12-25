// HOME · THE MOCK'S PICTURES OF WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE (launcher-mock.tsx; approvals.ts): the
// question about a host an app wants to reach, in the dock's bar, and the window of a send in a role in its three
// states (the dock's own sheet; a layer's own page; refused). Drawn with Home's own style sheets, by the builders
// Home's page draws them with, on sample words. PICTURES: a press on them does nothing here, and the window's
// frame is put together here as main.ts `drawRoleAsk` puts it together (its title bar, strip and foot are the page's).
//
// THE QUESTION ABOUT A HOST IS DRAWN FROM A SAMPLE OF WHAT THE HOSTS REGISTRY ANSWERS, by the rule Home's page asks
// by (hosts-core.ts `hostVerdict`, approvals.ts `hostAsked`): the picture is what the rule makes of that answer.
//
// THE STATES (a fragment of the address; each with `-long` for long names and long words):
//   #host-ask         an app asks about the person's OWN registered host: their files there
//   #host-ask-others  a host that OTHERS registered, and no host of the person's: to contact it
//   #host-ask-nobody  a server NOBODY registered (here with a port): to contact it; nobody here vouches for it
//   #host-ask-port    a host with a port whose NAME is registered: what is registered is the name
//   #role-approve    a send in a role: the dock's own sheet, before a key is used
//   #role-layer      a send in a role: the page of the account's own sign-in service is up
//   #role-refused    a send in a role that the account's service refused, with the reason it gave
import { approvalBody, hostAsked, hostQuestion, layerWords, refusalSaid, refusedBy } from "./approvals";
import { namedApp } from "./arrive";
import { hostVerdict } from "./hosts-core";
import { type Entered, type Relay, approvalOf, pathWords, relayStart, stripOf } from "./roles-core";
import "./roles.css";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

const LONG_APP = { app: "a-very-long-acct1", name: "The Longest Name An App's Listing Can Have, Give Or Take" };
const LONG_ACCOUNT = "The Amalgamated Union of Longshore Workers, Local 2026";
const LONG_REASON = "We do not send on a Sunday, nor on any day on which fewer than three of the five of us have read what is to be sent; ask again on Monday, and bring the minutes of the meeting with you. Thank you all the same.";
/** The page of an account's own sign-in service, as a sample: its own words and its own press, in its own frame. */
const LAYER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 12px">Two of three owners must approve what Larimer LLC sends.</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Propose to the owners</button></body>`;

/** Where the mock's network is served from, and what it is called. */
const HERE = { host: "home.psibase.example" };
const NETWORK = "Psibase";
// (A long host: what follows its last hyphen is wider than the bar, and has nothing in it a browser breaks a line at.)
const LONG_HOST = "files.a-rather-long-name-of-a-host.anameofonelabelthatnobrowserbreaksbyitselfhoweverlongitis.andonemorelabel.example.org";
const MANY = ["hosting-co1", "files4all", "store-it-99", "big-disks-7", "more1", "more2"];
/**
 * THE SAMPLES OF THE QUESTION ABOUT A HOST: the host an app asks about, who the registry says registered its name,
 * and the hosts the person lists as their own; each with short words and with long ones.
 */
const HOSTS: Record<string, Record<"short" | "long", { host: string; registered: string[]; mine: string[] }>> = {
    "host-ask": { short: { host: "files.example.org", registered: ["hosting-co1"], mine: ["hosting-co1"] }, long: { host: LONG_HOST, registered: MANY, mine: MANY } },
    "host-ask-others": { short: { host: "files.example.org", registered: ["hosting-co1"], mine: ["my-own-host7"] }, long: { host: LONG_HOST, registered: MANY, mine: [] } },
    "host-ask-nobody": { short: { host: "node.example.org:8332", registered: [], mine: ["my-own-host7"] }, long: { host: `bitcoin.${LONG_HOST}:18332`, registered: [], mine: [] } },
    "host-ask-port": { short: { host: "files.example.org:8443", registered: ["hosting-co1"], mine: ["hosting-co1"] }, long: { host: `${LONG_HOST}:18443`, registered: MANY, mine: MANY } },
};

/** The mock's state for the fragment `hash`, drawn under `stage` and in the page's body; a fragment that names none of them: whatever was drawn is taken away. */
export const approvalsState = (hash: string, el: El, mark: (account: string, label: string) => Node): void => {
    document.getElementById("bar")?.remove();
    document.getElementById("ask")?.remove();
    const [, word, long] = /^#(host-ask(?:-others|-nobody|-port)?|role-approve|role-layer|role-refused)(-long)?$/.exec(hash) ?? [];
    if (!word) return;
    const asker = long ? LONG_APP : { app: "psitube", name: "PsiTube Video" };
    if (word in HOSTS) {
        const sample = HOSTS[word][long ? "long" : "short"];
        const verdict = hostVerdict(sample.host, HERE, { registered: sample.registered, mine: sample.mine });
        // (A sample the rule asks nobody about draws nothing: the walk then finds no question.)
        if (!("ask" in verdict)) return;
        const bar = el("div", { id: "bar" }, ...hostQuestion(el, hostAsked({ app: asker.app, ...verdict.ask }, { listed: asker.name, where: HERE, network: NETWORK }), false));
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
