// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, and
// a strip ABOVE the page (not part of it) that says it is sample data and
// shows each state (`?show=<state>` in the address).
import type { SharedHooks } from "./hooks";
import { makeDummy } from "./hooks-dummy";

const SHOW = { in: "In one already", invited: "Invited to one", first: "In none yet", fails: "Sending fails", today: "Where none can be made", out: "Signed out" } as const;
type Show = keyof typeof SHOW;
const ACCOUNTS = ["alice", "bob", "carol", "dave", "teamspace"];

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "in";

const dummy = makeDummy({
    user: show === "out" ? "" : "alice",
    accounts: [...ACCOUNTS, "treasury", "bookclub"],
    groups:
        show === "first"
            ? []
            : [
                  { account: "treasury", people: ["alice", "bob", "carol"], invited: ["dave"], needed: 2, approvers: 3, waiting: [{ id: 7, proposer: "bob", reason: "Pay the hosting bill", approvals: 1, needed: 2, actions: [{ service: "tokens", method: "credit" }] }] },
                  ...(show === "invited" ? [{ account: "bookclub", people: ["bob", "carol"], invited: ["alice"], needed: 2, approvers: 2, wanted: 2 }] : []),
              ],
    sendFails: show === "fails" ? () => "The network did not take it: alice has too little to pay for it." : undefined,
    // (Where the hooks can make none and cannot ask the dock to switch: the lists and their presses are still there.)
    canMake: show !== "today",
    canSwitch: show !== "today",
});

const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
bar.append(`Mock with sample data. You are alice. Accounts there are: ${ACCOUNTS.join(", ")}.`);
for (const [name, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${name}`;
    to.setAttribute("aria-current", String(name === show));
    bar.append(to);
}
document.body.prepend(bar);

export const hooks: SharedHooks = dummy;
