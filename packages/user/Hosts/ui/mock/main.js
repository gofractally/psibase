// THE HOSTS PAGE, AS A LAYOUT TO LOOK AT (see hooks.js: every answer is made up, nothing is sent).
//
// Only what is the same for every kind of provider: an account's providers, what it paid each in advance and
// the most each may take in a month ("Your providers"); registering as a provider UNDER providers that exist, who
// approve it and then say whether it is in sync ("Provide hosting", "Connected through you"); and the tree that
// makes, from the producers down ("Network").
// WHO MAY CHANGE WHICH FOLDER IS NOT HERE: that is a share, on the folder itself, in Files
// (../../../Ipfs/ui/mockups/change.html). The page holds no rule of its own: what an account's send becomes
// (done at once, or a proposal that waits for the account's approvers) is the answer's kind, as for every app
// in a role.
//
// WORDS. On the screen: provider, balance, paid in advance, limit, approve. Never: host key, root, session,
// signature, multi-sig, auth service, action, deposit address, cap.
import { hooks, me, scheme, terminal } from "./hooks.js";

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
        h("a", { href: `?${new URLSearchParams({ ...Object.fromEntries(here), view: "network" })}`, class: on === "network" ? "on" : "", text: "Network" }),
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

/** The two ways a provider's node keeps up, in a person's words; the technical names are behind Details only. */
const KIND = { state: "Keeps the current state", replay: "Replays every transaction" };
const KIND_HINT = { state: "It is sent what each block changed. Lighter to run; it takes the changes on trust from who it connects through.", replay: "It runs every transaction itself. Heavier to run; it checks everything it is told." };
const STATUS = (n) => (n.status === "sync" ? "In sync" : n.status === "behind" ? `Behind by ${n.behind} blocks` : `Disconnected since ${n.since}`);
const dot = (n) => h("span", { class: `dot ${n.status}`, "aria-hidden": "true" });

const provider = () => {
    const p = hooks.provider();
    const asked = hooks.asked(p.account);
    const done = asked.length > 0;
    const trusted = asked.some((x) => x.state === "approved");
    const field = (label, hint, control) => h("label", { class: "field" }, h("span", {}, label, hint ? h("small", { text: hint }) : null), control);
    const box = (value, attrs = {}) => h("input", { value, ...attrs });
    const check = (label, on) => h("label", { style: "display:inline-flex;gap:6px;align-items:center;min-height:44px;margin-right:14px" }, h("input", { type: "checkbox", checked: on, style: "width:20px;height:20px;flex:none;min-height:0" }), label);
    const kind = here.get("kind") === "replay" ? "replay" : "state";
    const picked = new Set((here.get("through") ?? "northhost,betaprod").split(",").filter(Boolean));
    if (done)
        return [
            tabs("provider"),
            h("h1", { text: trusted ? `${p.account} is a provider` : `${p.account} is registered` }),
            h("p", {
                class: "lead",
                text: trusted
                    ? "People can choose it for their files now. Others see it as in sync, behind or disconnected by what the providers above it say."
                    : "Nobody connects to it yet: each provider you asked to connect through has to approve you first. You can wait, or ask others.",
            }),
            saidLine(),
            h("h2", { text: "Connecting through" }),
            h(
                "div",
                { class: "card" },
                asked.map((x) =>
                    h(
                        "div",
                        { class: "row", "data-through": x.through, "data-state": x.state },
                        face(x.through),
                        h("div", { class: "who" }, h("b", { text: hooks.nameOf(x.through) }), h("small", { text: x.state === "waiting" ? `Waiting for ${hooks.nameOf(x.through)} to approve you` : x.state === "approved" ? `Approved · ${KIND[x.kind].toLowerCase()} · ${hooks.upstreams().find((u) => u.account === x.through)?.[x.kind]} PSI a day` : `${hooks.nameOf(x.through)} declined` })),
                        h("span", { class: x.state === "approved" ? "okline" : "chip", text: x.state === "waiting" ? "Waiting for approval" : x.state === "approved" ? "✓ Connected" : "Declined" }),
                    ),
                ),
            ),
            h("p", { class: "foot", text: "Registering needs nobody's approval; connecting does. Until one of them approves, other providers and people's devices do not trust this node." }),
            h("div", { class: "acts" }, h("a", { class: "btn", href: `?${new URLSearchParams({ ...Object.fromEntries(here), view: "through" })}`, text: "Who connects through you" })),
        ];
    return [
        tabs("provider"),
        h("h1", { text: "Provide hosting" }),
        h("p", { class: "lead", text: `Register ${p.account} as a provider: people keep their files on your node and pay you in advance. Anybody may register. To be trusted, a provider that is already connected has to approve you.` }),
        saidLine(),
        h(
            "div",
            { class: "steps" },
            h("h2", { text: "Your node" }),
            h("div", { class: "card" }, field("This node answers for", null, h("output", { text: p.account })), field("Its key", "Made and kept by the node. It cannot be copied out.", h("output", { text: p.nodeKey }))),
            h("h2", { text: "Address" }),
            h("div", { class: "card" }, field("Domain", "Where people's devices reach your node", box(p.domain)), h("p", { class: "row okline", text: `✓ ${p.domain} answers as ${p.account}` })),
            h("h2", { text: "How your node keeps up" }),
            h(
                "div",
                { class: "card" },
                ["state", "replay"].map((k) => h("label", { class: "radio" }, h("input", { type: "radio", name: "kind", value: k, checked: kind === k, onchange: () => (here.set("kind", k), draw()) }), h("span", {}, KIND[k], h("small", { text: KIND_HINT[k] })))),
            ),
            h("details", { class: "foot", open: here.get("details") === "1" }, h("summary", { text: "Details" }), h("p", { text: "Keeps the current state: a delta state provider. Replays every transaction: an action replay provider. The provider you connect through knows which one you are." })),
            h("h2", { text: "Connect through" }),
            h(
                "div",
                { class: "card" },
                hooks.upstreams().map((u) =>
                    h(
                        "label",
                        { class: "radio", "data-upstream": u.account },
                        h("input", { type: "checkbox", name: "through", value: u.account, checked: picked.has(u.account), onchange: (e) => (e.target.checked ? picked.add(u.account) : picked.delete(u.account), here.set("through", [...picked].join(",")), draw()) }),
                        h("span", { style: "flex:1" }, u.name, h("small", { text: `${u.role === "producer" ? "Producer" : "Provider"} · ${u.account}` })),
                        h("span", { class: "from", text: `${u[kind]} PSI a day` }),
                    ),
                ),
            ),
            h("p", { class: "foot", "data-through-cost": "", text: picked.size ? `Each of them has to approve you. Once connected you pay ${[...picked].map((a) => hooks.upstreams().find((u) => u.account === a)[kind]).reduce((n, x) => n + Number(x), 0).toFixed(2)} PSI a day in all.` : "Pick at least one: a provider nobody approved is not trusted by anybody." }),
            h("h2", { text: "What you charge a provider that connects through you" }),
            h("div", { class: "card" }, field(KIND.state, "PSI a day", box("0.10", { name: "fee-state", inputmode: "decimal" })), field(KIND.replay, "PSI a day", box("0.40", { name: "fee-replay", inputmode: "decimal" }))),
            h("h2", { text: "Prices for people" }),
            h("div", { class: "card" }, field("Storage", "PSI for 1 GB kept 30 days", box("0.50", { inputmode: "decimal" })), field("Traffic", "PSI for 1 GB sent or received", box("0.02", { inputmode: "decimal" })), field("Before paying", "What a new customer may use before paying in advance, in PSI", box("5.00", { inputmode: "decimal" }))),
            h("h2", { text: "Your listing" }),
            h("div", { class: "card" }, field("Name", null, box("Acme Hosting")), field("One line", null, box("Fast storage in Frankfurt and Zurich")), field("You offer", null, h("span", {}, check("Files", true), check("Mailbox", false), check("Relay", false))), field("Countries", "Where your nodes are, as you say", box("DE, CH"))),
        ),
        h("div", { class: "acts" }, h("button", { class: "btn pri", type: "button", "data-do": "register", disabled: !picked.size, onclick: () => (hooks.register(p.account, [...picked], kind, {}), (said = { kind: "done", text: `${p.account} is registered. It waits for approval.` }), draw(), scrollTo(0, 0)), text: "Register" })),
    ];
};

// ------------------------------------------------------------------ the provider above: who asks to connect through it, and what it says of those connected

const through = () => {
    const asking = hooks.asking(me);
    const connected = hooks.connected(me);
    const fee = (k) => hooks.upstreams().find((u) => u.account === me)?.[k] ?? "0.10";
    return [
        tabs("provider"),
        h("h1", { text: "Connected through you" }),
        h("p", { class: "lead", text: `Providers that reach the network through ${hooks.nameOf(me)}. You approve each before it can connect; from then the network takes your word for whether it is in sync.` }),
        saidLine(),
        h("h2", { text: "Asking to connect through you" }),
        h(
            "div",
            { class: "card" },
            asking.length
                ? asking.map((a) =>
                      h(
                          "div",
                          { class: "row", "data-asking": a.who },
                          face(a.who),
                          h("div", { class: "who" }, h("b", { text: hooks.nameOf(a.who) }), h("small", { text: `${a.who} · ${KIND[a.kind].toLowerCase()} · would pay you ${fee(a.kind)} PSI a day` })),
                          h(
                              "span",
                              { class: "pair" },
                              h("button", { class: "btn danger", type: "button", "data-decline": a.who, onclick: () => (hooks.answer(me, a.who, false), (said = { kind: "done", text: `Declined. ${hooks.nameOf(a.who)} cannot connect through you.` }), draw()), text: "Decline" }),
                              h("button", { class: "btn pri", type: "button", "data-approve": a.who, onclick: () => (hooks.answer(me, a.who, true), (said = { kind: "done", text: `Approved. ${hooks.nameOf(a.who)} can connect through you now.` }), draw()), text: "Approve" }),
                          ),
                      ),
                  )
                : h("p", { class: "empty", text: "Nobody is asking." }),
        ),
        h("h2", { text: "Connected" }),
        h(
            "div",
            { class: "card" },
            connected.map((n) =>
                h(
                    "div",
                    { class: "row", "data-connected": n.account, "data-status": n.status },
                    dot(n),
                    h("div", { class: "who" }, h("b", { text: n.name }), h("small", { text: `${STATUS(n)}${n.status !== "off" ? ` · ${n.ms} ms` : ""} · ${KIND[n.kind].toLowerCase()} · ${fee(n.kind)} PSI a day` })),
                ),
            ),
        ),
        h("p", { class: "foot", text: "In sync, behind and disconnected are what your node sees of each, said to the network for you. Nobody types them." }),
    ];
};

// ------------------------------------------------------------------ the network: who connects through whom, from the producers down

const network = () => {
    const place = [];
    const find = (list, path) => list.some((n) => (n.account === me ? (place.push(...path), true) : find(n.below, [...path, n])));
    find(hooks.network(), []);
    const node = (n, depth) => [
        h(
            "div",
            { class: `row tree${n.account === me ? " me" : ""}`, "data-node": n.account, "data-depth": depth, style: `padding-left:${16 + depth * 22}px` },
            dot(n),
            h("div", { class: "who" }, h("b", { text: n.account === me ? "You" : n.name }), h("small", { text: `${n.role === "producer" ? "Producer" : n.role === "person" ? "Your devices" : `Provider · ${KIND[n.kind].toLowerCase()}`} · ${STATUS(n)}${n.ms && n.status !== "off" ? ` · ${n.ms} ms` : ""}${n.again ? " · shown above too" : ""}` })),
        ),
        n.below.map((b) => node(b, depth + 1)),
    ];
    return [
        tabs("network"),
        h("h1", { text: "Network" }),
        h("p", { class: "lead", "data-place": "", text: place.length ? `You connect through ${place.at(-1).name}${place.length > 1 ? `, which connects through ${place.slice(0, -1).reverse().map((n) => n.name).join(", then ")}` : ""}.` : "Who connects through whom, from the producers down." }),
        h("div", { class: "card", style: "margin-top:16px" }, hooks.network().map((n) => node(n, 0))),
        h("p", { class: "foot" }, h("span", { class: "dot sync" }), " In sync  ", h("span", { class: "dot behind" }), " Behind  ", h("span", { class: "dot off" }), " Disconnected. Each is what the one above says. The time is how long an answer takes, where it was reported."),
    ];
};

const term = () => [tabs("network"), h("h1", { text: "The network in a terminal" }), h("pre", { class: "term", text: terminal() })];

function draw() {
    const view = here.get("view") ?? "mine";
    page.replaceChildren(...(view === "provider" ? provider() : view === "through" ? through() : view === "network" ? network() : view === "terminal" ? term() : mine()).flat(Infinity).filter(Boolean));
}
draw();
