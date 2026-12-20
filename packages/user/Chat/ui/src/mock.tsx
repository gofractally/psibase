// CHAT'S PAGE ON MADE-UP DATA: the same screens (./app.tsx) over the plugin
// the unit tests draw them over (./test/fake-plugin.ts: conversations in
// memory that answer the page's live queries and take what the person does
// as the plugin does), with no node, no supervisor and no key. Built to one
// file that opens from disk (`yarn mock`, ../vite.mock.config.mts): for
// looking at the page while it is worked on, and for the walk
// (../e2e/chat-mock.mjs).
//
// WHO IS SIGNED IN is the address's `as` (…/index.html?as=<account>, any
// account but the sample's own); "alice" where it names none.
// WHAT OTHERS DO is said from outside, through `window.chatMock`: the walk
// says it, and a person at the page says it in the browser's console.
// NOTHING OF THE SAMPLE HAPPENS BY ITSELF, but one thing: a message the
// person sends is "sent" a moment later, as on a network.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createHashRouter } from "react-router-dom";

import { isAccountName } from "@shared/lib/account-form";

import { App, routes } from "@/app";
import type { Methods } from "@/plugin";
import { noRtc } from "@/rtc/none";
import { FakePlugin, hex16, worded } from "@/test/fake-plugin";

import "./chat.css";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
/** How long a message of the person's own is on its way here. */
const ON_ITS_WAY = 400;

/** The made-up plugin, and the made-up network behind it: what is sent arrives. */
class MockPlugin extends FakePlugin {
    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        const result = await super.call(method, args);
        if (method === "send_text" || method === "retry")
            setTimeout(() => {
                for (const conv of this.convs) for (const line of conv.messages) if (line.state === "sending") line.state = "sent";
                this.told();
            }, ON_ITS_WAY);
        return result;
    }
}

const asked = new URLSearchParams(location.search).get("as") ?? "";
const plugin = new MockPlugin(isAccountName(asked) ? asked : "alice").ready();
const me = plugin.me;
const now = Date.now();
plugin.now = now;

// ---- the sample ----
/** An account whose name is hashed: the plugin has its number's text, and Profiles its name. */
const far = worded("alexandra-longname-4821");
plugin.contact("bob", "", "Bob Marsh").contact("carol", "Carol").account("dave", "Dave Lin").account("erin", "Erin Vale").account(far, "Alexandra");

// Bob: a few lines over two days; the last two are not read yet.
plugin.dm(1, "bob");
plugin.say(1, "bob", "Are you coming on Saturday?", now - 26 * HOUR);
plugin.say(1, me, "Yes. I bring the ladder.", now - 25 * HOUR, { state: "read" });
plugin.say(1, "bob", "Good. Nine o'clock at the gate.", now - 20 * MINUTE);
plugin.say(1, "bob", "And bring gloves.", now - 19 * MINUTE);
plugin.conv(hex16(1)).read_to = now - HOUR;

// Carol: a long one, to read back through: 120 lines, all read.
plugin.dm(2, "carol");
for (let i = 1; i <= 120; i++) plugin.say(2, i % 3 ? "carol" : me, `Line ${i}`, now - 72 * HOUR + i * MINUTE, { state: "read" });
plugin.conv(hex16(2)).read_to = now;

// A group the person made.
plugin.group(3, "Garden club", [me, "bob", "carol", far], me);
plugin.say(3, me, "Garden club", now - 50 * HOUR, { kind: "group", note: "created" });
plugin.say(3, "carol", "The beans are up.", now - 3 * HOUR);
plugin.say(3, far, "Who has the key to the shed?", now - 2 * HOUR);
plugin.conv(hex16(3)).read_to = now;

// Somebody the person does not know wrote: a request.
plugin.dm(4, "erin", { request: true });
plugin.say(4, "erin", "Hello! Bob gave me your name. May I ask you about the plot next to yours?", now - 5 * MINUTE);

// ---- what others do, said from outside ----
const chatMock = {
    /** A line somebody else wrote arrives in conversation `n` of the sample. */
    arrives: (n: number, from: string, text: string) => {
        plugin.say(n, from, text, (plugin.now = Math.max(plugin.now + 1000, Date.now())));
        plugin.told();
    },
    /** The node sends the plugin the service's events (`true`), or stops. */
    followed: (on: boolean) => {
        plugin.followed = on;
        plugin.told();
    },
    /** How many live queries the page has opened so far, and how many are open now. */
    queries: () => ({ opened: plugin.asked.length, open: plugin.open }),
    /** How often the page said `method` to the plugin. */
    said: (method: keyof Methods) => plugin.made(method).length,
    /** How often the page said that the person opened Chat or came back to the list. */
    refreshed: () => plugin.refreshed,
};
declare global {
    interface Window {
        chatMock: typeof chatMock;
    }
}
window.chatMock = chatMock;

// ---- the page ----
const none = { read: async () => ({ kind: "none" as const }), save: async () => undefined };
createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App plugin={plugin} reads={plugin} rtc={noRtc()} router={createHashRouter(routes)} seeds={() => none} onProceed={() => undefined} />
    </StrictMode>,
);
