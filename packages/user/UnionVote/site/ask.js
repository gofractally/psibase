// UNION VOTE'S ASK PAGE: the body of Home's one window while somebody acts as a union.
//
// Home frames this page for the union's layer and hands it, by the dock's messages, THE WHOLE of what the union
// would send, and the member (the parent) who would open the motion. This page draws each action in its owner's
// words (the host's render-action), asks what only Union Vote needs (the motion's title; whether the member's yes
// goes with it), and on Continue hands back `said`: a record the plugin packed and reads again in `wrap`.
// It sends nothing itself. Back and Cancel are Home's.
//
// WHICH MEMBER THE PARENT IS (gofractally/psibase#2718). Home says the parent by its NAME. The union's record, read
// here, says each member by the text of its NUMBER, which for a name that does not fit the number is `#…` and never
// the name. So the parent's row is found by the text of the number of its name (`numberText`: the network's own
// coder says both), and never by the name: a member whose name is hashed was told it "is not a member" of its own
// union, above the button that opened its motion.
//
// CONTINUE TAKES NO PRESS UNTIL IT HAS STOOD STILL (gofractally/psibase#2945). Home sizes the frame this page is
// shown in, and the page can be scrolled in it: a press on its way to Continue can land where something else stands
// by then. The library's `standing` watches where Continue stands, and the button takes a press only once it has
// stood there for `STANDING_MS`. Held, it is drawn as this site draws a button that takes no press (uv.css,
// `.uv-btn:disabled`); the title and the yes are never held. ENTER IN THE TITLE FIELD is a press on Continue and
// arrives where a press does (the form's `submit`), which looks again itself: a press can come in the same instant
// as a move, before the page was told of the move.
import { STANDING_MS, accountName, accountNumber, dockOrigin, standing } from "/common/common-lib.js";
import { UNION, ask, count, h, plugin, reasonOf, span } from "/lib.js";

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

/** Continue, once the question is drawn; and whether its press is being handed on. */
let go = null;
let pressing = false;
const answering = () => [go];
let setting = false;
/** Continue as it is now: it takes a press when none is being handed on and it has stood still. (`still` looks, and a look may tell: `setting`.) */
const setLive = () => {
    if (setting || !go) return;
    setting = true;
    try {
        go.disabled = pressing || !stood.still();
    } finally {
        setting = false;
    }
};
const stood = standing(answering, STANDING_MS, () => setLive());

const drawWhole = async ({ account, parent, actions }) => {
    const [{ union }, lines] = await Promise.all([ask(`query { union(account: "${account}") { ${UNION} } }`), Promise.all(actions.map((action) => host("render-action", { action })))]);
    const written = numberText(parent);
    const seat = union?.members.find((m) => m.account === written);
    const says = actions.map((a, i) => lines[i]?.headline ?? `${a.service}: ${a.method}`);
    const title = h("input", { class: "uv-box", id: "title", name: "title", maxlength: "120", required: true, autocomplete: "off", value: says[0].slice(0, 120) });
    const yes = h("input", { type: "checkbox", id: "vote-yes", checked: true });
    const status = h("p", { class: "uv-said bad", role: "alert", hidden: true });
    go = h("button", { class: "uv-btn yes", type: "submit", data: { act: "continue" }, text: "Continue" });
    const form = h(
        "form",
        {
            class: "uv-body",
            data: { account, parent },
            onsubmit: async (e) => {
                e.preventDefault();
                // THE LOOK AT THE PRESS ITSELF (and at Enter in the title field): not still, and nothing is handed on.
                if (!stood.still()) return setLive();
                if (!title.value.trim()) return;
                pressing = true;
                setLive();
                try {
                    const said = await plugin("ask-said", [title.value.trim(), yes.checked]);
                    post({ type: "wrap-said", said: hex(said) });
                    // Handed on: nothing is watched any more, and no timer is left.
                    stood.stop();
                } catch (err) {
                    pressing = false;
                    status.hidden = false;
                    status.textContent = `Nothing was handed on. ${reasonOf(err)}`;
                    // (The line came above Continue and moved it: this looks, and holds it for the moment.)
                    setLive();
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
    setLive();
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

// (Loaded only in a frame: ask-entry.js. `post` says nothing to a parent that is not Home.)
post({ type: "wrap-ready" });
