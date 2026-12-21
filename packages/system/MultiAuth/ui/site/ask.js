// auth-multi's ask page (see ask.html). It speaks to the dock that framed it, in the dock's messages:
//   page -> dock   wrap-ready                       loaded
//   dock -> page   wrap-whole {account, parent, actions[{sender, service, method, rawData: hex}]}
//   page -> dock   render-action {id, action}       -> rendered {id, headline, detail}
//   page -> dock   wrap-said {said: hex}            the person went on: the plugin's own packed bytes
//   page -> dock   wrap-refused {reason}            the person said no
// The bytes of "wrap-said" are packed by this service's plugin (api.pack-said), which is also who reads them.
import { STANDING_MS, getSupervisor, standing } from "/common/common-lib.js";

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

// WHEN "CONTINUE" TAKES A PRESS AT ALL (the library's `standing`, gofractally/psibase#2945). The frame this page is
// shown in is Home's to size: it is made as tall as this page says it is, after the question is drawn; the page can
// be scrolled in it; the line above the button comes and goes. A press that is on its way to something else can then
// land on "Continue", which has come to be there. So the button takes no press until it has stood where it is, in a
// window of the same size and scroll, for the library's `STANDING_MS`, and any move starts that again. (The reason
// and the time answer nothing by themselves: they are read at the button's press, which is held.)
/** The button that answers: the way on. None until the question is drawn. */
let go = null;
/** The person's answer is on its way, or was given. */
let pressing = false;
/** The buttons that answer the question: the one. */
const answering = () => [go];
let setting = false;
/** Whether the button takes a press now; a button that takes none is drawn as this site draws one (`off`). */
const setLive = () => {
    // (Its look may tell of a move, which comes here again: once is enough.)
    if (setting || !go) return;
    setting = true;
    try {
        const off = pressing || !stood.still();
        go.disabled = off;
        go.classList.toggle("off", off);
    } finally {
        setting = false;
    }
};
// (Moved: held. Stood for the moment: live again, unless an answer is on its way.)
const stood = standing(answering, STANDING_MS, () => setLive());

const draw = async () => {
    const { account, parent, actions } = whole;
    // (This frame has nobody signed in of its own; the plugin, which the supervisor calls as the person, reads the rule.)
    const [lines, rule] = await Promise.all([Promise.all(actions.map(rendered)), supervisor().functionCall({ service: "auth-multi", plugin: "plugin", intf: "api", method: "accountRule", params: [account] }).catch((e) => (console.error(`ask: the rule of ${account} was not read: ${e?.message ?? e}`), null))]);
    const reason = el("textarea", { id: "reason", maxlength: "500", placeholder: "Say why, for the other approvers", "aria-describedby": "reason-note" });
    const lifetime = el("select", { id: "lifetime" }, LIFETIMES.map(([seconds, label]) => el("option", { value: String(seconds), text: seconds === 0 && rule ? `${count(Math.round(Number(rule.lifetime) / 86400), "day")} (as ${account} has it set)` : label })));
    const status = el("p", { class: "note", id: "status", role: "status" });
    // (Held as it is made: `setLive` says when it takes a press.)
    go = el("button", { class: "go lg off", type: "button", text: "Continue", disabled: true, data: { do: "continue" } });
    // (Cancel and Back are the window's own, in its foot: this page has only the way on.)
    go.addEventListener("click", async () => {
        if (pressing) return;
        // THE BUTTON HAS STOOD WHERE IT IS FOR THE MOMENT, or the press is not taken: looked at here, at the press,
        // since a move can come in the same instant and before any event of it. The button is drawn held, and
        // nothing is answered.
        if (!stood.still()) return setLive();
        pressing = true;
        status.className = "note";
        status.textContent = "";
        setLive();
        try {
            // Packed by the plugin: a page packs no bytes.
            const said = await supervisor().functionCall({ service: "auth-multi", plugin: "plugin", intf: "api", method: "packSaid", params: [reason.value, Number(lifetime.value)] });
            tell({ type: "wrap-said", said: hex(said) });
            status.textContent = "Going on…";
            // Said: Home goes on with it and hears this page no more. Nothing is watched any longer: no timer is left.
            stood.stop();
        } catch (e) {
            pressing = false;
            status.className = "note bad";
            status.textContent = e?.message ?? String(e);
            // (The line stands above the button: as it comes the button moves, and is held for that.)
            setLive();
        }
    });
    page.replaceChildren(
        el("h1", { text: `${account} sends by proposal`, data: { account } }),
        el("p", { class: "lead dim", data: { rule: "" }, text: rule ? `${rule.needed} of its ${count(Number(rule.approvers), "approver")} must approve before this is sent.${parent ? ` It is proposed by ${parent}.` : ""}` : parent ? `It is proposed by ${parent}; its approvers decide.` : "Its approvers decide." }),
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
    // LAST, when everything is drawn: whether the button takes a press, from where it now stands (a question that has
    // just come on screen has moved: it stands for its moment first).
    setLive();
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
        // (The line stands above the button: as it comes the button moves.)
        stood.look();
    }
});

// (Loaded only in a frame: ask-entry.js.)
if (framed) tell({ type: "wrap-ready" });
