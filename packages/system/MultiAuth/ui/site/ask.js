// auth-multi's ask page (see ask.html). It speaks to the dock that framed it, in the dock's messages:
//   page -> dock   wrap-ready                       loaded
//   dock -> page   wrap-whole {account, parent, actions[{sender, service, method, rawData: hex}]}
//   page -> dock   render-action {id, action}       -> rendered {id, headline, detail}
//   page -> dock   wrap-said {said: hex}            the person went on: the plugin's own packed bytes
//   page -> dock   wrap-refused {reason}            the person said no
// The bytes of "wrap-said" are packed by this service's plugin (api.pack-said), which is also who reads them.
import { getSupervisor } from "/common/common-lib.js";

const page = document.getElementById("page");
const el = (tag, attrs = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
        if (k === "text") node.textContent = v;
        else if (k === "class") node.className = v;
        else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
        else if (k === "data") Object.assign(node.dataset, v);
        else if (v !== false && v != null) node.setAttribute(k, v === true ? "" : String(v));
    }
    node.append(...children.flat(Infinity).filter((c) => c != null && c !== false));
    return node;
};

// The dock is this network's Home, and only the window that framed this page.
const HOME = `${location.protocol}//home.${location.host.slice(location.host.indexOf(".") + 1)}`;
const framed = window.parent !== window;
const tell = (message) => window.parent.postMessage({ dock: 1, ...message }, HOME);
const waiting = new Map(); // render-action requests by id
let whole = null;
let nextId = 1;

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const count = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** What an action says, as its own service tells it through the host; the plain line where it does not. */
const rendered = (action) =>
    new Promise((done) => {
        const id = nextId++;
        // (The text of a method's number that is no name, `#...`, is not said: the service alone.)
        const plain = { headline: action.method.startsWith("#") ? action.service : `${action.service}: ${action.method}`, detail: null };
        waiting.set(id, (answer) => done(answer?.headline ? answer : plain));
        tell({ type: "render-action", id, action });
        setTimeout(() => waiting.delete(id) && done(plain), 5000);
    });

// (No progress strip of the library's here: this page waits for the person, with a call open the whole while, and
// the strip would lie over its heading. The page says "One moment…" until it has drawn.)
const supervisor = () => getSupervisor({ progress: false });

const LIFETIMES = [[0, "As the account has it set"], [86400, "1 day"], [3 * 86400, "3 days"], [7 * 86400, "7 days"], [30 * 86400, "30 days"]];

// THE RULE OF AN ACCOUNT, AS THE PLUGIN ANSWERS IT (api.account-rule), and it has three answers: a rule; none (the
// account is not shown to whoever is signed in); or THE READ FAILED, and then the plugin says why in words. A FAILED
// READ IS NEVER "NO RULE": `unread` is what the plugin said, as it came, and the page shows it in the rule's place.
// Where a failure came with no words the page says that the rule could not be read, itself.
// (This frame has nobody signed in of its own; the plugin, which the supervisor calls as the person, reads the rule.)
const ruleOf = (account) =>
    supervisor()
        .functionCall({ service: "auth-multi", plugin: "plugin", intf: "api", method: "accountRule", params: [account] })
        .then(
            (rule) => ({ rule: rule ?? null }),
            (e) => ({ rule: null, unread: String(e?.message ?? "").trim() || `The rule of ${account} could not be read.` }),
        );

const draw = async () => {
    const { account, parent, actions } = whole;
    const [lines, { rule, unread }] = await Promise.all([Promise.all(actions.map(rendered)), ruleOf(account)]);
    const reason = el("textarea", { id: "reason", maxlength: "500", placeholder: "Say why, for the other approvers", "aria-describedby": "reason-note" });
    const lifetime = el("select", { id: "lifetime" }, LIFETIMES.map(([seconds, label]) => el("option", { value: String(seconds), text: seconds === 0 && rule ? `${count(Math.round(Number(rule.lifetime) / 86400), "day")} (as ${account} has it set)` : label })));
    const status = el("p", { class: "note", id: "status", role: "status" });
    const go = el("button", { class: "go lg", type: "button", text: "Continue", data: { do: "continue" } });
    // (Cancel and Back are the window's own, in its foot: this page has only the way on.)
    go.addEventListener("click", async () => {
        go.disabled = true;
        status.className = "note";
        status.textContent = "";
        try {
            // Packed by the plugin: a page packs no bytes.
            const said = await supervisor().functionCall({ service: "auth-multi", plugin: "plugin", intf: "api", method: "packSaid", params: [reason.value, Number(lifetime.value)] });
            tell({ type: "wrap-said", said: hex(said) });
            status.textContent = "Going on…";
        } catch (e) {
            go.disabled = false;
            status.className = "note bad";
            status.textContent = e?.message ?? String(e);
        }
    });
    page.replaceChildren(
        el("h1", { text: `${account} sends by proposal`, data: { account } }),
        // (The send goes by proposal whatever the rule says, read or not: the way on stays, and who proposes is still said.)
        ...(unread === undefined
            ? [el("p", { class: "lead dim", data: { rule: "" }, text: rule ? `${rule.needed} of its ${count(Number(rule.approvers), "approver")} must approve before this is sent.${parent ? ` It is proposed by ${parent}.` : ""}` : parent ? `It is proposed by ${parent}; its approvers decide.` : "Its approvers decide." })]
            : [el("p", { class: "lead bad", data: { unread: "" }, text: unread }), ...(parent ? [el("p", { class: "lead dim", data: { proposer: "" }, text: `It is proposed by ${parent}.` })] : [])]),
        el("ul", { class: "whole", data: { whole: "" } }, actions.map((a, i) => el("li", { data: { action: `${a.service}/${a.method}` } }, el("b", { text: lines[i].headline }), el("small", { text: `${a.service} · sent by ${a.sender}` })))),
        el("label", { for: "reason", text: "Why" }),
        reason,
        el("p", { class: "note", id: "reason-note", text: `The other approvers of ${account} see this with the proposal.` }),
        el("label", { for: "lifetime", text: "Stays open for" }),
        lifetime,
        status,
        el("div", { class: "acts" }, go),
    );
    // How tall the page is, for Home's window to fit it (the contract's optional wrap-height); told again when it changes.
    const fit = () => tell({ type: "wrap-height", height: Math.ceil(page.getBoundingClientRect().height) });
    fit();
    new ResizeObserver(fit).observe(page);
    reason.focus();
};

window.addEventListener("message", (event) => {
    if (event.origin !== HOME || event.source !== window.parent || event.data?.dock !== 1) return;
    const m = event.data;
    if (m.type === "wrap-whole" && !whole) {
        whole = { account: String(m.account), parent: m.parent ? String(m.parent) : null, actions: (m.actions ?? []).map((a) => ({ sender: String(a.sender), service: String(a.service), method: String(a.method), rawData: String(a.rawData ?? "") })) };
        void draw();
    } else if (m.type === "rendered") {
        const done = waiting.get(m.id);
        waiting.delete(m.id);
        done?.({ headline: m.headline, detail: m.detail ?? null });
    } else if (m.type === "wrap-short") {
        const status = document.getElementById("status");
        if (status) (status.className = "note bad"), (status.textContent = `This device holds ${m.held} of the ${m.needed} keys it takes.`);
    }
});

if (framed) tell({ type: "wrap-ready" });
else page.replaceChildren(el("p", { class: "dim", text: "This page is shown by Home when a shared account is asked to send something. There is nothing to do here on its own." }));
