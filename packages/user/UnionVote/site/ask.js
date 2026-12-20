// UNION VOTE'S ASK PAGE: the body of Home's one window while somebody acts as a union.
//
// Home frames this page for the union's layer and hands it, by the dock's messages, THE WHOLE of what the union
// would send, and the member (the parent) who would open the motion. This page draws each action in its owner's
// words (the host's render-action), asks what only Union Vote needs (the motion's title; whether the member's yes
// goes with it), and on Continue hands back `said`: a record the plugin packed and reads again in `wrap`.
// It sends nothing itself. Back and Cancel are Home's.
//
// THE UNION IS READ AS A LIVE QUERY OF THE APP'S CLIENT PLUGIN (`/live.js`, ../queries/asked.graphql), once: the
// form is drawn from its first answer and is the person's from then on.
//
// WHICH MEMBER THE PARENT IS (gofractally/psibase#2718). Home says the parent by its NAME; whoever is signed in at
// the plugin need not be the parent. The plugin says each member with the text of its NUMBER (`number`), which for
// a name that does not fit the number is `#…` and never the name. So the parent's row is found by the text of the
// number of its name (`numberText`: the network's own coder says both), and never by the name: a member whose name
// is hashed was told it "is not a member" of its own union, above the button that opened its motion.
import { accountName, accountNumber, dockOrigin } from "/common/common-lib.js";
import { count, h, plugin, reasonOf, span } from "/lib.js";
import { watch } from "/live.js";

const DOCK = 1;
const page = document.getElementById("page");
const home = dockOrigin();
const post = (message) => home && window.parent !== window && window.parent.postMessage({ dock: DOCK, ...message }, home);

/** Host calls from this frame: asked by id, answered by a message of the answering type. */
let next = 1;
const waiting = new Map();
const host = (type, body) =>
    new Promise((resolve) => {
        const id = next++;
        waiting.set(id, resolve);
        post({ type, id, ...body });
        // A host that does not answer: nothing is known.
        setTimeout(() => waiting.delete(id) && resolve(null), 4000);
    });

const hex = (bytes) => [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
/** The text of the number of the account `name` names; empty: it is no account's name. */
const numberText = (name) => accountName(accountNumber(name));

/** The union `account` as the plugin answers it first; null: there is none. A read that failed is thrown in its words. */
const unionOf = (account) =>
    new Promise((resolve, reject) => {
        const stop = watch("asked", { account }, (item) => {
            // (Stopped once this answer has been handed over: `stop` is not there yet while the first one is.)
            queueMicrotask(() => stop());
            if (item.error) reject(new Error(item.error));
            else resolve(item.data.union);
        });
    });

const drawWhole = async ({ account, parent, actions }) => {
    const [union, lines] = await Promise.all([unionOf(account), Promise.all(actions.map((action) => host("render-action", { action })))]);
    const written = numberText(parent);
    const seat = union?.members.find((m) => m.number === written);
    const says = actions.map((a, i) => lines[i]?.headline ?? `${a.service}: ${a.method}`);
    const title = h("input", { class: "uv-box", id: "title", name: "title", maxlength: "120", required: true, autocomplete: "off", value: says[0].slice(0, 120) });
    const yes = h("input", { type: "checkbox", id: "vote-yes", checked: true });
    const status = h("p", { class: "uv-said bad", role: "alert", hidden: true });
    const go = h("button", { class: "uv-btn yes", type: "submit", data: { act: "continue" }, text: "Continue" });
    const form = h(
        "form",
        {
            class: "uv-body",
            data: { account, parent },
            onsubmit: async (e) => {
                e.preventDefault();
                if (!title.value.trim()) return;
                go.disabled = true;
                try {
                    const said = await plugin("ask-said", [title.value.trim(), yes.checked]);
                    post({ type: "wrap-said", said: hex(said) });
                } catch (err) {
                    status.hidden = false;
                    status.textContent = `Nothing was handed on. ${reasonOf(err)}`;
                    go.disabled = false;
                }
            },
        },
        h("h2", { class: "uv-h", text: "The whole transaction" }),
        h("div", { class: "uv-says", data: { says: "" } }, says.map((s, i) => h("div", { text: s }, h("small", { text: `sent as ${account} · described by ${actions[i].service}` })))),
        h("h2", { class: "uv-h", text: "Union Vote needs" }),
        h("label", { class: "uv-field" }, h("span", { text: "Motion title" }), title),
        h("div", { class: "uv-field" }, h("span", { text: "Voting period" }), h("div", { class: "uv-fixed", text: union ? `${span(union.period)}, set by ${account}` : "" })),
        h("label", { class: "uv-check" }, yes, h("span", { text: seat ? `Vote yes with ${parent}'s ${count(seat.votes, "vote")} as the motion opens` : `Vote yes for ${parent} as the motion opens` })),
        h("p", { class: "uv-fee", text: seat ? `Members vote by votes held. ${parent} holds ${seat.votes} of ${union.totalVotes} votes; a motion passes at ${union.needed}.` : `${parent} is not a member of ${account}: only a member opens a motion.` }),
        status,
        h("div", { class: "uv-acts one" }, go),
    );
    page.replaceChildren(h("div", { class: "uv-askhead" }, h("span", { class: "uv-logo", "aria-hidden": "true", text: "U" }), h("div", {}, h("small", { text: "Union Vote" }), h("b", { text: `New motion for ${account}` }))), form);
    title.focus();
    title.select();
};

window.addEventListener("message", (event) => {
    if (event.origin !== home || event.source !== window.parent) return;
    const said = event.data;
    if (!said || said.dock !== DOCK) return;
    if (said.type === "wrap-whole") void drawWhole(said).catch((e) => page.replaceChildren(h("p", { class: "uv-note bad", role: "alert", text: `This could not be shown. ${reasonOf(e)}` })));
    else if (said.type === "rendered" || said.type === "working" || said.type === "vault-held") {
        const resolve = waiting.get(said.id);
        if (resolve) waiting.delete(said.id), resolve(said);
    }
});

if (home && window.parent !== window) post({ type: "wrap-ready" });
else page.replaceChildren(h("p", { class: "uv-note", text: "This page is shown by Home when somebody acts as a union. There is nothing to do here by itself." }));
