// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, a
// chooser that is the browser's own file input, and a strip ABOVE the page
// (not part of it) to show each sample account and each state of the Program
// tab (`?show=<state>` in the address).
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
    trusted: show === "none" || show === "out" ? [] : [{ account: "alice", app: "appstore", since: 1_779_000_000 }],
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
for (const [where, words] of Object.entries(ACCOUNTS)) bar.append(to(words, `#${where}`, false));
const line = document.createElement("span");
line.style.flexBasis = "100%";
bar.append(line, "Program tab:");
for (const [name, words] of Object.entries(SHOW)) bar.append(to(words, `?show=${name}#program`, name === show));
document.body.prepend(bar);

export const hooks: AccountsHooks = dummy;
