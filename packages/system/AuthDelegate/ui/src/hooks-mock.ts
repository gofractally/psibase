// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, and
// a strip ABOVE the page (not part of it) that says it is sample data and
// shows each state (`?show=<state>` in the address).
import type { NewAccountHooks } from "./hooks";
import { makeDummy } from "./hooks-dummy";

// (The page of the account in use, index.html, has states of its own: the account is one alice owns, or alice herself.)
const OWNER_PAGE = document.getElementById("page")?.dataset.page === "owner";
const SHOW: Record<string, string> = OWNER_PAGE
    ? { in: "An account alice owns", first: "An account with no owner", out: "Signed out" }
    : { in: "Signed in", first: "Owns none yet", fails: "Sending fails", today: "As the network answers today", out: "Signed out" };
type Show = string;
/** The sample names that exist already. */
const TAKEN = ["bobsmith1", "teamspace"];

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "in";

const dummy = makeDummy({
    user: show === "out" ? "" : "alice",
    taken: TAKEN,
    owned: show === "in" || show === "fails" ? ["corner-shop"] : [],
    // (auth-delg's plugin says who owns the account in use, as of when the page was opened.)
    // (Today's plugin has no list of what a person owns, and a page cannot ask the dock to switch.)
    listsOwned: show !== "today",
    canSwitch: show !== "today",
    sendFails: show === "fails" ? () => "The network did not take it: alice has too little to pay for it." : undefined,
});

const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
bar.append(OWNER_PAGE ? "Mock with sample data." : `Mock with sample data. You are alice. Taken: ${TAKEN.join(", ")}.`);
if (OWNER_PAGE && show === "in") dummy.become("corner-shop");
for (const [name, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${name}`;
    to.setAttribute("aria-current", String(name === show));
    bar.append(to);
}
document.body.prepend(bar);

export const hooks: NewAccountHooks = dummy;
