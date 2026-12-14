// THE HOSTS PAGE, AS A LAYOUT TO LOOK AT (see hooks.js: every answer is made up, nothing is sent).
//
// Two things a person does here: say WHO MAY WRITE FILES for an account ("People"), and register as a provider
// ("Provide hosting"). The page holds no rule of its own: what an account's send becomes (done at once, or a
// proposal that waits for the account's approvers) is the answer's kind, as for every app in a role.
//
// WORDS. On the screen: provider, files, write, approve, balance. Never: host key, root, session, signature,
// multi-sig, auth service, action.
import { acting, hooks, me, scheme } from "./hooks.js";

if (scheme === "dark" || scheme === "light") document.documentElement.dataset.scheme = scheme;
const here = new URLSearchParams(location.search);
const page = document.getElementById("page");

const h = (tag, attrs = {}, ...children) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
        if (k === "text") e.textContent = v;
        else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
        else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
    }
    for (const c of children.flat(Infinity)) if (c != null && c !== false) e.append(c);
    return e;
};
const COLOURS = ["#b0413e", "#2f6fb3", "#3d8a5a", "#8a5fb0", "#b07a2f", "#2f8f96"];
const face = (name) => h("span", { class: "face", style: `background:${COLOURS[[...name].reduce((n, c) => n + c.charCodeAt(0), 0) % COLOURS.length]}`, text: name[0].toUpperCase(), "aria-hidden": "true" });
const list = (names) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

/** What just happened: `done`, `proposed` (it waits for the account's approvers) or `bad` (nothing was sent). */
let said;
const saidLine = () => said && h("p", { id: "said", class: `said ${said.kind}`, role: "status", "data-kind": said.kind, text: said.text });
/** What an account's send answered, in the words every app uses for it. */
const sayOf = (answer, account, done) => (said = answer.kind === "proposed" ? { kind: "proposed", text: `Proposed for ${account} — waiting for approval` } : { kind: "done", text: done });

const tabs = (on) =>
    h(
        "nav",
        { class: "tabs" },
        h("a", { href: `?${new URLSearchParams({ ...Object.fromEntries(here), view: "people" })}`, class: on === "people" ? "on" : "", text: "People" }),
        h("a", { href: `?${new URLSearchParams({ ...Object.fromEntries(here), view: "provider" })}`, class: on === "provider" ? "on" : "", text: "Provide hosting" }),
    );

// ------------------------------------------------------------------ who may write files for an account

const people = () => {
    const account = hooks.account();
    const how = hooks.sends(account);
    const own = !acting;
    const writers = hooks.writers(account);
    const waiting = hooks.waiting(account);
    const input = h("input", { name: "person", placeholder: "Account name", autocomplete: "off", autocapitalize: "none", maxlength: "18", "aria-label": "Add a person" });
    if (here.get("typed")) input.value = here.get("typed");
    const add = () => {
        const who = input.value.trim().toLowerCase();
        if (!who) return;
        here.delete("typed");
        if (!hooks.exists(who)) said = { kind: "bad", text: `There is no account ${who}. Nothing was sent.` };
        else if (writers.some((w) => w.who === who)) said = { kind: "bad", text: `${who} may write files for ${account} already.` };
        else sayOf(hooks.add(account, who), account, `${who} may write files for ${account} now.`);
        draw();
    };
    const remove = (who) => {
        sayOf(hooks.remove(account, who), account, `${who} can no longer write files for ${account}.`);
        draw();
    };
    const rows = [
        ...writers.map((w) => {
            const leaving = waiting.some((p) => p.remove === w.who);
            return h(
                "div",
                { class: "row", "data-writer": w.who },
                face(w.who),
                h("div", { class: "who" }, h("b", { text: w.who }), h("small", { text: `Since ${w.since} · ${how.shared ? `approved by ${list(w.by)}` : "added by you"}` })),
                leaving ? h("span", { class: "chip", text: "Removal waiting for approval" }) : h("button", { class: "btn danger", type: "button", "data-remove": w.who, onclick: () => remove(w.who), text: "Remove" }),
            );
        }),
        ...waiting
            .filter((p) => p.add)
            .map((p) =>
                h(
                    "div",
                    { class: "row", "data-waiting": p.add },
                    face(p.add),
                    h("div", { class: "who" }, h("b", { text: p.add }), h("small", { text: `Proposed by ${p.by} · ${p.approved.length} of ${how.needed} approvals` })),
                    h("span", { class: "chip", text: "Waiting for approval" }),
                ),
            ),
    ];
    const mine = own ? hooks.writesFor(me) : [];
    const leavingAsk = here.get("ask") === "leave" && mine[0];
    return [
        tabs("people"),
        h("h1", { text: `Who may write files for ${own ? "you" : account}` }),
        h("p", {
            class: "lead",
            text: how.shared
                ? `${account} sends only what ${how.needed} of its ${how.of} approvers agree to, so it cannot save a file by itself. The people here write its files on their own, each signing in as themselves. ${account}'s balance with its providers pays for what they store.`
                : "You can always write your own files. People you add here can write them too, and your balance with your providers pays for what they store.",
        }),
        saidLine(),
        h("h2", { text: "People" }),
        h("div", { class: "card" }, rows.length ? rows : h("p", { class: "empty", text: how.shared ? `Nobody yet. Until somebody is added, nobody can write files for ${account}.` : "Nobody but you." }), h("form", { class: "add row", onsubmit: (e) => (e.preventDefault(), add()) }, input, h("button", { class: "btn pri", type: "submit", "data-do": "add", text: "Add" }))),
        h("p", {
            class: "foot",
            text: `Somebody on this list can add, replace and delete ${own ? "your" : `${account}'s`} files and use up ${own ? "your" : "its"} storage. They cannot change this list, add money or take money back.${how.shared ? ` Changing the list needs ${how.needed} approvals.` : ""}`,
        }),
        mine.length
            ? [
                  h("h2", { text: "Accounts you write files for" }),
                  h(
                      "div",
                      { class: "card" },
                      mine.map((a) =>
                          h(
                              "div",
                              { class: "row", "data-writes-for": a },
                              face(a),
                              h("div", { class: "who" }, h("b", { text: a }), h("small", { text: "You write its files as yourself" })),
                              h("button", { class: "btn danger", type: "button", "data-leave": a, onclick: () => ((said = undefined), here.set("ask", "leave"), draw()), text: `Stop writing for ${a}` }),
                          ),
                      ),
                  ),
                  leavingAsk
                      ? h(
                            "div",
                            { class: "card sheet", role: "alertdialog", "aria-label": `Stop writing for ${leavingAsk}` },
                            h("p", {}, h("b", { text: `Stop writing files for ${leavingAsk}?` })),
                            h("p", { class: "lead", text: `You will still read its files as long as you are one of its approvers. To write again, ${leavingAsk} has to add you, which needs its approvals.` }),
                            h(
                                "div",
                                { class: "acts" },
                                h("button", { class: "btn", type: "button", onclick: () => (here.delete("ask"), draw()), text: "Cancel" }),
                                h("button", { class: "btn pri", type: "button", "data-do": "leave", onclick: () => (hooks.leave(leavingAsk), here.delete("ask"), (said = { kind: "done", text: `You no longer write files for ${leavingAsk}.` }), draw()), text: "Stop writing" }),
                            ),
                        )
                      : null,
              ]
            : null,
    ];
};

// ------------------------------------------------------------------ what an approver is shown (Shared accounts' page)

const approval = () => {
    const p = hooks.waiting("larimerllc")[0];
    const how = hooks.sends("larimerllc");
    const sentence = p && (p.add ? `Let ${p.add} write files for larimerllc` : `Stop ${p.remove} writing files for larimerllc`);
    return [
        h("h1", { text: "What an approver sees" }),
        h("p", { class: "lead", text: `${me} opens larimerllc's waiting list in Shared accounts. The sentence and the lines under it are Hosts' own words for what would be sent.` }),
        h(
            "div",
            { class: "frame" },
            h("small", { text: "Shared accounts · larimerllc · Waiting" }),
            saidLine(),
            p
                ? h(
                      "div",
                      { class: "card sheet" },
                      h("p", {}, h("b", { text: sentence })),
                      h("p", { class: "lead", text: p.add ? `${p.add} will be able to add, replace and delete larimerllc's files at its providers, signing in as ${p.add}. larimerllc's balance pays. ${p.add} cannot change this list or move money.` : `${p.remove} will no longer be able to write larimerllc's files. What ${p.remove} wrote stays.` }),
                      h("p", { class: "foot", style: "margin:10px 0 0", text: `Proposed by ${p.by} · ${p.approved.length} of ${how.needed} approvals (${list(p.approved)})` }),
                      h(
                          "div",
                          { class: "acts" },
                          h("button", { class: "btn", type: "button", text: "Not now" }),
                          h("button", { class: "btn pri", type: "button", "data-do": "approve", onclick: () => ((said = hooks.approve(p.id).kind === "sent" ? { kind: "done", text: "Approved and sent." } : { kind: "done", text: "Approved. It waits for one more." }), draw()), text: "Approve and send" }),
                      ),
                  )
                : h("p", { class: "empty", text: "Nothing waits for you." }),
        ),
    ];
};

// ------------------------------------------------------------------ what somebody not on the list is told (Files' page)

const refusal = () => [
    h("h1", { text: "Somebody who is not on the list" }),
    h("p", { class: "lead", text: `${me} is one of larimerllc's approvers and reads its files, but is not on the list. This is what Files says when ${me} tries to upload.` }),
    h(
        "div",
        { class: "frame" },
        h("small", { text: "Files · larimerllc" }),
        h("p", { id: "said", class: "said bad", role: "alert", "data-kind": "bad", text: `${me} is not allowed to write files for larimerllc. Nothing was uploaded.` }),
        h("div", { class: "card sheet" }, h("p", { class: "lead", text: "An approver of larimerllc can add you under Hosts › People. It needs larimerllc's approvals." }), h("div", { class: "acts" }, h("button", { class: "btn plain", type: "button", text: "Open Hosts" }))),
    ),
];

// ------------------------------------------------------------------ a provider registers

const provider = () => {
    const p = hooks.provider();
    const done = here.get("state") === "registered" || said?.kind === "done";
    const field = (label, hint, control) => h("label", { class: "field" }, h("span", {}, label, hint ? h("small", { text: hint }) : null), control);
    const box = (value, attrs = {}) => h("input", { value, ...attrs });
    const check = (label, on) => h("label", { style: "display:inline-flex;gap:6px;align-items:center;min-height:44px;margin-right:14px" }, h("input", { type: "checkbox", checked: on, style: "width:20px;height:20px;flex:none;min-height:0" }), label);
    return [
        tabs("provider"),
        h("h1", { text: done ? `${p.account} is a provider` : "Provide hosting" }),
        h("p", { class: "lead", text: done ? "People can choose it for their files now. They see it as verified while your node answers at its address." : `Register ${p.account} as a provider: people keep their files on your node and pay you in advance. Anybody may register; nobody has to approve it.` }),
        saidLine(),
        h(
            "div",
            { class: "steps" },
            h("h2", { text: "Your node" }),
            h("div", { class: "card" }, field("This node answers for", null, h("output", { text: p.account })), field("Its key", "Made and kept by the node. It cannot be copied out.", h("output", { text: p.nodeKey }))),
            h("h2", { text: "Address" }),
            h("div", { class: "card" }, field("Domain", "Where people's devices reach your node", box(p.domain)), h("p", { class: "row okline", text: `✓ ${p.domain} answers as ${p.account}` })),
            h("h2", { text: "Prices" }),
            h("div", { class: "card" }, field("Storage", "PSI for 1 GB kept 30 days", box("0.50", { inputmode: "decimal" })), field("Traffic", "PSI for 1 GB sent or received", box("0.02", { inputmode: "decimal" })), field("Before paying", "What a new customer may use before paying in advance, in PSI", box("5.00", { inputmode: "decimal" }))),
            h("h2", { text: "Your listing" }),
            h("div", { class: "card" }, field("Name", null, box("Acme Hosting")), field("One line", null, box("Fast storage in Frankfurt and Zurich")), field("You offer", null, h("span", {}, check("Files", true), check("Mailbox", false), check("Relay", false))), field("Countries", "Where your nodes are, as you say", box("DE, CH"))),
        ),
        done ? null : h("div", { class: "acts" }, h("button", { class: "btn pri", type: "button", "data-do": "register", onclick: () => ((said = { kind: "done", text: `${p.account} is registered.` }), draw(), scrollTo(0, 0)), text: "Register" })),
    ];
};

function draw() {
    const view = here.get("view") ?? "people";
    page.replaceChildren(...(view === "approve" ? approval() : view === "files" ? refusal() : view === "provider" ? provider() : people()).flat(Infinity).filter(Boolean));
}
draw();
