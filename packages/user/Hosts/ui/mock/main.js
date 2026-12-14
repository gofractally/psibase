// THE HOSTS PAGE, AS A LAYOUT TO LOOK AT (see hooks.js: every answer is made up, nothing is sent).
//
// Only what is the same for every kind of provider: an account's providers, what it paid each in advance and
// the most each may take in a month ("Your providers"), and registering as a provider ("Provide hosting").
// WHO MAY CHANGE WHICH FOLDER IS NOT HERE: that is a share, on the folder itself, in Files
// (../../../Ipfs/ui/mockups/change.html). The page holds no rule of its own: what an account's send becomes
// (done at once, or a proposal that waits for the account's approvers) is the answer's kind, as for every app
// in a role.
//
// WORDS. On the screen: provider, balance, paid in advance, limit, approve. Never: host key, root, session,
// signature, multi-sig, auth service, action, deposit address, cap.
import { hooks, me, scheme } from "./hooks.js";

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
        h("a", { href: `?${new URLSearchParams({ ...Object.fromEntries(here), view: "mine" })}`, class: on === "mine" ? "on" : "", text: "Your providers" }),
        h("a", { href: `?${new URLSearchParams({ ...Object.fromEntries(here), view: "provider" })}`, class: on === "provider" ? "on" : "", text: "Provide hosting" }),
    );

// ------------------------------------------------------------------ an account's providers: balance, money in advance, monthly limit

const mine = () => {
    const account = hooks.account();
    const how = hooks.sends(account);
    const own = account === me;
    return [
        tabs("mine"),
        h("h1", { text: own ? "Your providers" : `${account}'s providers` }),
        h("p", { class: "lead", text: `Who keeps ${own ? "your" : `${account}'s`} files, what ${own ? "you have" : `${account} has`} paid each in advance, and the most each may take in a month.${how.shared ? ` A change here needs ${how.needed} of ${account}'s ${how.of} approvers.` : ""}` }),
        saidLine(),
        hooks.providers(account).map((p) => {
            const limit = h("input", { name: "limit", value: p.limit, inputmode: "decimal", "aria-label": "Monthly limit in PSI", style: "max-width:110px;flex:none" });
            const amount = h("input", { name: "amount", value: "5.00", inputmode: "decimal", "aria-label": "Amount in PSI", style: "max-width:110px;flex:none" });
            return [
                h("h2", { text: p.offers.join(" · ") }),
                h(
                    "div",
                    { class: "card", "data-provider": p.account },
                    h("div", { class: "row" }, face(p.account), h("div", { class: "who" }, h("b", { text: p.name }), h("small", { text: `${p.account} · ${p.countries} · ${p.verified ? "verified" : "not verified"} · ${p.price}` }))),
                    h("div", { class: "row" }, h("div", { class: "who" }, h("b", { "data-balance": "", text: `${p.balance} PSI` }), h("small", { text: `Paid in advance · ${p.used} PSI used this month` })), h("form", { class: "pair", onsubmit: (e) => (e.preventDefault(), sayOf(hooks.pay(account, p.account, amount.value), account, `${amount.value} PSI paid in advance to ${p.name}.`), draw()) }, amount, h("button", { class: "btn", type: "submit", "data-do": "pay", text: "Add money" }))),
                    h("div", { class: "row" }, h("div", { class: "who" }, h("b", { text: "Monthly limit" }), h("small", { "data-limit": "", text: `${p.name} may take at most ${p.limit} PSI a month. Lowering it counts from next month.` })), h("form", { class: "pair", onsubmit: (e) => (e.preventDefault(), sayOf(hooks.setLimit(account, p.account, limit.value), account, `${p.name} may take at most ${limit.value} PSI a month now.`), draw()) }, limit, h("button", { class: "btn", type: "submit", "data-do": "limit", text: "Save" }))),
                ),
            ];
        }),
        h("p", { class: "foot", text: `Up to 5 providers. To take back what is paid in advance, give the provider notice first (${hooks.providers(account)[0]?.notice ?? "30 days"}).` }),
    ];
};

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
    const view = here.get("view") ?? "mine";
    page.replaceChildren(...(view === "provider" ? provider() : mine()).flat(Infinity).filter(Boolean));
}
draw();
