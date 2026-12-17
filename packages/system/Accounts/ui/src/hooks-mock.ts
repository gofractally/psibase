// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, a
// chooser that is the browser's own file input, and a strip ABOVE the page
// (not part of it) to show each sample account and each state of the Program
// tab (`?show=<state>` in the address).
//
// The files the person picks here are checked as the dummy checks them (the
// first bytes) and go nowhere.
import type { AccountsHooks } from "./hooks";
import { type DummyFile, makeDummy } from "./hooks-dummy";
import { buildView, markAlways } from "./spec-view";

const SHOW = {
    none: "No program",
    runs: "Runs a program",
    asks: "An app asks",
    two: "Two apps ask",
    fails: "Sending fails",
    out: "Signed out",
} as const;
type Show = keyof typeof SHOW;

const query = new URLSearchParams(window.location.search);
const asked = query.get("show") as Show | null;
/** "Build status": a marker on every item, saying what it needs (src/spec-status.ts). Off unless asked for. */
const status = query.get("status") === "on";
/** "What to build": the build list, in the page's place. */
const building = query.get("view") === "build";
/** The address of a state of the mock, keeping what else is on. */
const where = (change: Record<string, string>, hash = window.location.hash) => {
    const next = new URLSearchParams({ show, ...(status ? { status: "on" } : {}), ...change });
    for (const [name, value] of [...next]) if (!value) next.delete(name);
    return `?${next}${hash}`;
};
const show: Show = asked && asked in SHOW ? asked : "runs";

/** The browser's file input, as the host's chooser. */
const pick = () =>
    new Promise<DummyFile | null>((resolve) => {
        const input = document.createElement("input");
        input.type = "file";
        input.addEventListener("cancel", () => resolve(null));
        input.addEventListener("change", () => {
            const file = input.files?.[0];
            if (!file) return resolve(null);
            void file.arrayBuffer().then((bytes) => resolve({ name: file.name, bytes: new Uint8Array(bytes) }));
        });
        input.click();
    });

const dummy = makeDummy({
    user: show === "out" ? "" : "alice",
    program: show === "none" ? { known: true, runs: false } : { known: true, runs: true, since: 1_776_000_000 },
    // (Where an app asks, none is trusted yet: a trusted app is not asked about.)
    trusted: show === "runs" || show === "fails" ? [{ account: "alice", app: "appstore", since: 1_779_000_000 }] : [],
    sendFails: show === "fails" ? () => "The network did not take it: alice has too little to pay for a program of this size." : undefined,
    pick,
});
if (show === "asks" || show === "two") dummy.appAsks("appstore", "alice");
if (show === "two") dummy.appAsks("files", "alice", 1_204_003);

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
// The sample accounts (src/hooks-dummy.ts): you are alice throughout.
const ACCOUNTS = {
    "alice/profile": "alice (you)",
    "acme/authority": "acme (a company: CEO manages, board of three controls)",
    "liddell/security": "liddell (a recovery is under way)",
    "teaparty/authority": "teaparty (an account you created)",
};
bar.append("Mock with sample data. You are alice. Accounts:");
for (const [account, words] of Object.entries(ACCOUNTS)) bar.append(to(words, building ? where({}, `#${account}`) : `#${account}`, false));
const line = document.createElement("span");
line.style.flexBasis = "100%";
bar.append(line, "Program tab:");
for (const [name, words] of Object.entries(SHOW)) bar.append(to(words, where({ show: name }, "#program"), name === show && !building));
// For the builder, not part of the product: what each item needs, and the list of it all.
const tools = document.createElement("span");
tools.style.flexBasis = "100%";
bar.append(tools, "For the builder:");
const toggle = to(status ? "Build status: on" : "Build status: off", where({ status: status ? "" : "on" }), status);
toggle.dataset.testid = "mock-status";
// (The tab the person is on is kept: the address is made when it is pressed.)
toggle.addEventListener("click", () => void (toggle.href = where({ status: status ? "" : "on" })));
bar.append(toggle, to("What to build", where({ view: "build" }, ""), building));
const page = document.getElementById("page")!;
if (building) {
    page.hidden = true;
    page.after(buildView(document));
} else if (status) markAlways(page);
document.body.prepend(bar);

export const hooks: AccountsHooks = dummy;
