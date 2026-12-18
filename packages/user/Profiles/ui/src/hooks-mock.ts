// THE MOCK'S HOOKS (vite.mock.config.mts): the dummy with sample data, the browser's own file chooser, and a strip
// ABOVE the page (not part of it) to show each state (`?show=<state>` in the address). What is sent is confirmed
// after a moment, as a network would; nothing leaves the page.
import type { ProfilesHooks } from "./hooks";
import { NOW, makeDummy } from "./hooks-dummy";
import { choosePicture } from "./picture-file";

const SHOW = {
    filled: "A profile",
    empty: "A new account",
    asks: "An app asks",
    fails: "Sending fails",
    still: "Not updating by itself",
    out: "Signed out",
} as const;
type Show = keyof typeof SHOW;

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "filled";

const dummy = makeDummy({
    user: show === "out" ? "" : "alice",
    mine: show === "empty" ? {} : { displayName: "Alice Liddell", bio: "Curiouser and curiouser.", provider: "https://psibase.example" },
    decisions:
        show === "empty"
            ? {}
            : {
                  permissions: [
                      { app: "chat", since: NOW - 86_400 * 12 },
                      { app: "tokens", since: NOW - 86_400 * 3 },
                  ],
                  declined: [{ app: "forum", since: NOW - 86_400 * 30 }],
              },
    pick: choosePicture,
    settleAfterMs: 1200,
    sendFails: show === "fails" ? () => "the network did not take it" : undefined,
});
if (show === "still") dummy.follow(false);
if (show === "asks") dummy.appAsks("teams", "To show your team mates' names and pictures.");

const bar = document.createElement("nav");
bar.setAttribute("aria-label", "Mock states");
bar.style.cssText = "display:flex;flex-wrap:wrap;gap:6px 14px;padding:8px 12px;font:13px system-ui;background:#fff3c4;color:#3a2f00";
bar.append("Mock with sample data. You are alice.");
for (const [state, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${state}`;
    to.style.cssText = `color:inherit;${state === show ? "font-weight:700" : ""}`;
    bar.append(to);
}
document.body.prepend(bar);

export const hooks: ProfilesHooks = dummy.hooks;
