// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, a
// chooser that is the browser's own file input, and a strip ABOVE the page
// (not part of it) to show each state. `?show=<state>` in the address.
//
// The files the person picks here are checked as the dummy checks them (the
// first bytes) and go nowhere.
import type { AccountsHooks } from "./hooks";
import { type DummyFile, makeDummy } from "./hooks-dummy";

const SHOW = {
    none: "No program",
    runs: "Runs a program",
    asks: "An app asks",
    two: "Two apps ask",
    fails: "Sending fails",
    out: "Signed out",
} as const;
type Show = keyof typeof SHOW;

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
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
    trusted: show === "none" || show === "out" ? [] : [{ account: "alice", app: "workshop", since: 1_779_000_000 }],
    sendFails: show === "fails" ? () => "The network did not take it: alice has too little to pay for a program of this size." : undefined,
    pick,
});
if (show === "asks" || show === "two") dummy.appAsks("packages", "alice");
if (show === "two") dummy.appAsks("appstore", "alice", 1_204_003);

// The strip: sample data is said to be sample data, outside the page.
const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
bar.append("Mock with sample data. Show:");
for (const [name, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${name}#program`;
    to.setAttribute("aria-current", String(name === show));
    bar.append(to);
}
document.body.prepend(bar);

export const hooks: AccountsHooks = dummy;
