// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, and
// a strip ABOVE the page (not part of it) to show each sample account and
// the states a click does not reach (`?show=<state>` in the address).
//
// THE PANELS. In the product the control panel inside an Owner or Manager
// card is the auth service's own page, in a frame. Here each is a sample
// page of the same kind, made in this file and given to the SAME frame the
// product uses (sandboxed, sized by the one number it posts): what is in it
// stands for what the service would draw, and nothing in it does anything.
import type { AccountsHooks, Panel } from "./hooks";
import { makeDummy } from "./hooks-dummy";
import { buildView, markAlways } from "./spec-view";

const SHOW = {
    tabs: "The tabs",
    asks: "An app asks",
    two: "Two apps ask",
    out: "Signed out",
} as const;
type Show = keyof typeof SHOW;

const query = new URLSearchParams(window.location.search);
const asked = query.get("show") as Show | null;
/** "Build status": a marker on every item, saying what it needs (src/spec-status.ts). Off unless asked for. */
const status = query.get("status") === "on";
/** "What to build": the build list, in the page's place. */
const building = query.get("view") === "build";
const show: Show = asked && asked in SHOW ? asked : "tabs";
/** The address of a state of the mock, keeping what else is on. */
const where = (change: Record<string, string>, hash = window.location.hash) => {
    const next = new URLSearchParams({ ...(show !== "tabs" ? { show } : {}), ...(status ? { status: "on" } : {}), ...change });
    for (const [name, value] of [...next]) if (!value || (name === "show" && value === "tabs")) next.delete(name);
    const text = String(next);
    return `${text ? `?${text}` : window.location.pathname.split("/").pop()}${hash}`;
};

// ------------------------------------------------------ the sample panels
const PANEL_STYLE = `
:root { color-scheme: light dark; --ink: #151922; --muted: #5b6474; --line: #e2e5eb; --panel: #ffffff; --accent: #3b5bdb; }
@media (prefers-color-scheme: dark) { :root { --ink: #eceef2; --muted: #9aa3b2; --line: #272b33; --panel: #181b21; --accent: #7c93ff; } }
* { box-sizing: border-box; }
html, body { margin: 0; background: transparent; }
body { padding: 0.9rem; color: var(--ink); font: 16px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }
h3 { font-size: 1rem; margin: 0 0 0.3rem; }
h3:not(:first-child) { margin-top: 1.1rem; }
p { margin: 0 0 0.4rem; }
small, .muted { color: var(--muted); font-size: 0.88rem; }
small { display: block; }
.row { display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; min-height: 44px; padding: 0.45rem 0; border-top: 1px solid var(--line); }
.name { color: var(--accent); font-weight: 650; }
.badge { display: inline-block; font-size: 0.75rem; font-weight: 600; color: var(--muted); border: 1px solid var(--line); border-radius: 999px; padding: 0.05rem 0.55rem; }
button { font: inherit; min-height: 44px; border: 1px solid var(--line); background: var(--panel); color: var(--ink); border-radius: 10px; padding: 0 1rem; flex: none; }
.actions { margin-top: 0.6rem; }
@media (max-width: 420px) { .actions button { width: 100%; } }
`;
/** The one thing a panel says to the page that frames it: how tall it is. */
const PANEL_SCRIPT = `
var say = function () { parent.postMessage(Math.ceil(document.body.getBoundingClientRect().height), "*"); };
addEventListener("load", say);
addEventListener("resize", say);
say();
`;
const PANELS: Record<string, (account: string) => string> = {
    "auth-sig": () => `
<h3>Passkeys</h3>
<p class="muted">The devices that sign in.</p>
<div class="row"><div>iPhone<small>Added Apr 5, 2025</small></div></div>
<div class="row"><div>MacBook Air <span class="badge">This device</span><small>Added Feb 9, 2026</small></div></div>
<div class="actions"><button type="button">Add a passkey</button></div>
<h3>Recovery</h3>
<p><span class="name">@bob42</span> can help you back in if you lose every passkey, after a wait of 7 days.</p>
<div class="actions"><button type="button">Change</button></div>`,
    "auth-multi": (account) => `
<h3>People</h3>
<p class="muted">Any 2 of these 3 people must approve.</p>
<div class="row"><div>Alice Liddell <span class="badge">You</span><small><span class="name">@alice1</span> · can approve</small></div></div>
<div class="row"><div>Dave Okafor<small><span class="name">@dave22</span> · can approve</small></div></div>
<div class="row"><div>Erin Sato<small><span class="name">@erin33</span> · can approve</small></div></div>
<div class="actions"><button type="button">Add a person</button></div>
<h3>Waiting for approval</h3>
<div class="row"><div>Make <span class="name">@frank8</span> the manager of <span class="name">@${account}</span><small>Asked by @dave22 yesterday · 1 of 2 approvals</small></div><button type="button">Approve</button></div>`,
};
const panel = (service: string, account: string): Panel => {
    const body = (PANELS[service] ?? (() => "<p>Nothing to set up.</p>"))(account);
    const page = `<!doctype html><html lang="en"><head><meta charset="UTF-8"><meta name="color-scheme" content="light dark"><title>${service}</title><style>${PANEL_STYLE}</style></head><body>${body}<script>${PANEL_SCRIPT}</script></body></html>`;
    // (A page from disk has no site to ask: the sample page travels in its own address. Its origin is none, "null".)
    return { address: `data:text/html;charset=utf-8,${encodeURIComponent(page)}`, origin: "null" };
};

const dummy = makeDummy({
    user: show === "out" ? "" : "alice1",
    // (Where an app asks, none is trusted yet: a trusted app is not asked about.)
    trusted: show === "tabs" ? [{ account: "acme24", app: "appstore", since: 1_779_000_000 }] : [],
    panel,
});
if (show === "asks" || show === "two") dummy.appAsks("appstore", "acme24");
if (show === "two") dummy.appAsks("files", "teaparty3", 1_204_003);

// The strip: sample data is said to be sample data, outside the page.
const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
const to = (words: string, href: string, current: boolean) => {
    const made = document.createElement("a");
    made.textContent = words;
    made.href = href;
    made.setAttribute("aria-current", String(current));
    return made;
};
const br = () => {
    const line = document.createElement("span");
    line.style.flexBasis = "100%";
    return line;
};
// The sample accounts (src/hooks-dummy.ts): you are alice1 throughout.
const ACCOUNTS = {
    "alice1/security": "alice1 (you)",
    "acme24/security": "acme24 (a company, shared)",
    "croquet5/security": "croquet5 (a club: nothing embedded)",
    "teaparty3/security": "teaparty3 (you created it)",
    "bob42/security": "bob42 (not yours)",
};
bar.append("Mock with sample data. You are alice1. Accounts:");
for (const [account, words] of Object.entries(ACCOUNTS)) bar.append(to(words, show === "tabs" && !building ? `#${account}` : where({ show: "", view: "" }, `#${account}`), false));
bar.append(br(), "Other states:");
for (const [name, words] of Object.entries(SHOW)) bar.append(to(words, where({ show: name, view: "" }, name === "tabs" ? "#profile" : ""), name === show && !building));
// For the builder, not part of the product: what each item needs, and the list of it all.
bar.append(br(), "For the builder:");
const toggle = to(status ? "Build status: on" : "Build status: off", where({ status: status ? "" : "on" }), status);
toggle.dataset.testid = "mock-status";
// (The tab the person is on is kept: the address is made when it is pressed.)
toggle.addEventListener("click", () => void (toggle.href = where({ status: status ? "" : "on" })));
bar.append(toggle, to("What to build", where({ view: "build" }, ""), building));
// A way out of Accounts (the App Store, an auth service's own page) leads nowhere from a file: said, not followed.
const said = document.createElement("span");
said.style.flexBasis = "100%";
said.dataset.testid = "mock-leaves";
said.hidden = true;
bar.append(said);
const page = document.getElementById("page")!;
page.addEventListener("click", (event) => {
    const link = (event.target as HTMLElement).closest?.("a[href^='http']") as HTMLAnchorElement | null;
    if (!link) return;
    event.preventDefault();
    said.hidden = false;
    said.textContent = `In the product "${link.textContent}" opens ${link.href} (another app's page). The mock stays here.`;
    said.scrollIntoView({ block: "nearest" });
});
if (building) {
    page.hidden = true;
    page.after(buildView(document));
} else if (status) markAlways(page);
document.body.prepend(bar);

export const hooks: AccountsHooks = dummy;
