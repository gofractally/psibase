// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, and
// a strip ABOVE the page (not part of it) that says it is sample data and
// shows each state (`?show=<state>` in the address).
import type { NewAccountHooks } from "./hooks";
import { makeDummy } from "./hooks-dummy";

const SHOW = { in: "Signed in", fails: "Sending fails", out: "Signed out" } as const;
type Show = keyof typeof SHOW;
/** The sample names that exist already. */
const TAKEN = ["bobsmith1", "teamspace"];

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "in";

const dummy = makeDummy({
    user: show === "out" ? "" : "alice",
    taken: TAKEN,
    sendFails: show === "fails" ? () => "The network did not take it: alice has too little to pay for it." : undefined,
});

const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
bar.append(`Mock with sample data. You are alice. Taken: ${TAKEN.join(", ")}.`);
for (const [name, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${name}`;
    to.setAttribute("aria-current", String(name === show));
    bar.append(to);
}
document.body.prepend(bar);

export const hooks: NewAccountHooks = dummy;
