// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, and
// a strip ABOVE the page (not part of it) to show each sample account and
// the states a click does not reach (`?show=<state>` in the address).
//
// THE PANELS inside the Owner and Manager cards are sample pages
// (panels-mock.ts), given to the same frame the product uses.
import type { AccountsHooks } from "./hooks";
import { makeDummy } from "./hooks-dummy";
import { samplePanel } from "./panels-mock";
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

const dummy = makeDummy({
    user: show === "out" ? "" : "alice1",
    // (Where an app asks, none is trusted yet: a trusted app is not asked about.)
    trusted: show === "tabs" ? [{ account: "acme24", app: "appstore", since: 1_779_000_000 }] : [],
    panel: samplePanel,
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
    "teaparty3/security": "teaparty3 (yours: a person holds it)",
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
    said.textContent = `In the product "${link.textContent || link.getAttribute("aria-label")}" opens ${link.href} (another app's page). The mock stays here.`;
    said.scrollIntoView({ block: "nearest" });
});
if (building) {
    page.hidden = true;
    page.after(buildView(document));
} else if (status) markAlways(page);
document.body.prepend(bar);

export const hooks: AccountsHooks = dummy;
