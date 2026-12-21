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
// NOTHING OF THE SAMPLE HAPPENS BY ITSELF, but what a network does after
// the person's own press: a message they send is "sent" a moment later; a
// huddle they join is connected a moment later; a ring nobody answers is a
// missed huddle after 30 s (../../DESIGN.md, "Calls").
//
// A HUDDLE (./components/huddle.tsx) ON MADE-UP MEDIA: no camera, no
// microphone and no screen is asked for and the browser asks nothing
// (./test/fake-rtc.ts: the pictures are drawn). EACH STATE OF IT HAS AN
// ADDRESS, …/index.html?show=<name> (the names: `SHOWS` below), which
// opens the conversation it is in; `window.chatMock.huddle` draws another
// (`show`) and says what others do in it.
// DARK OR LIGHT is the browser's own setting here (the node's script that
// applies the person's choice is not on a page on disk); the address's
// `scheme=dark` or `scheme=light` says one.
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createHashRouter } from "react-router-dom";

import { isAccountName } from "@shared/lib/account-form";

import { App, routes } from "@/app";
import type { Hex, Methods } from "@/plugin";
import type { Devices } from "@/rtc/types";
import { FakePlugin, hex16, worded } from "@/test/fake-plugin";
import { fakeRtc } from "@/test/fake-rtc";

import "./chat.css";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
/** How long a message of the person's own is on its way here. */
const ON_ITS_WAY = 400;
/** How long the connections of a huddle the person joins take to be made here. */
const CONNECTS = 700;
/** A ring nobody answers in this long is a missed huddle. */
const RING_MS = 30_000;

/** The made-up plugin, and the made-up network behind it: what is sent arrives. */
class MockPlugin extends FakePlugin {
    /** A state is being put there as it is (a `show`): nothing follows by itself. */
    staging = false;
    /** What to do once the page hears the plugin's `call` events (an event is not told again to a page that came later). */
    heard: (() => void) | null = null;
    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        const staged = this.staging;
        const result = await super.call(method, args);
        if (method === "send_text" || method === "retry")
            setTimeout(() => {
                for (const conv of this.convs) for (const line of conv.messages) if (line.state === "sending") line.state = "sent";
                this.told();
            }, ON_ITS_WAY);
        if (staged) return result;
        if (method === "call_accept") {
            const { call } = args as Methods["call_accept"]["args"];
            setTimeout(() => this.huddles.get(call)?.state === "connecting" && this.connected(call), CONNECTS);
        }
        if (method === "call_start") {
            const call = result as Hex;
            setTimeout(() => this.huddles.get(call)?.state === "ringing-out" && this.unanswered(call), RING_MS);
        }
        return result;
    }
    on: FakePlugin["on"] = (event, handler) => {
        const stop = super.on(event, handler);
        if (event === "call" && this.heard) {
            const heard = this.heard;
            this.heard = null;
            setTimeout(heard, 0);
        }
        return stop;
    };
}

const address = new URLSearchParams(location.search);
const asked = address.get("as") ?? "";
const plugin = new MockPlugin(isAccountName(asked) ? asked : "alice").ready();
const rtc = fakeRtc(plugin);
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

// A group the person made: five people, so that a huddle of it can be full without them.
plugin.group(3, "Garden club", [me, "bob", "carol", far, "dave"], me);
plugin.say(3, me, "Garden club", now - 50 * HOUR, { kind: "group", note: "created" });
plugin.say(3, "carol", "The beans are up.", now - 3 * HOUR);
plugin.say(3, far, "Who has the key to the shed?", now - 2 * HOUR);
plugin.conv(hex16(3)).read_to = now;

// Somebody the person does not know wrote: a request.
plugin.dm(4, "erin", { request: true });
plugin.say(4, "erin", "Hello! Bob gave me your name. May I ask you about the plot next to yours?", now - 5 * MINUTE);

// ---- a huddle: its states by name, and what others do in it ----
const BOB = 1;
const GROUP = 3;
const OK: Devices = { microphone: "ok", camera: "ok", screen: "ok" };
/** As a state is put there: the plugin is asked as the page asks it, and nothing follows by itself. */
const staged = <T,>(run: () => T): T => {
    plugin.staging = true;
    try {
        return run();
    } finally {
        plugin.staging = false;
    }
};
/** The call the person is in or is rung for now (the last the plugin told of). */
const current = (): Hex => {
    const call = [...plugin.huddles.keys()].at(-1);
    if (!call) throw new Error("The person is in no huddle: chatMock.huddle.show(name) draws one.");
    return call;
};
/** The conversation of the sample (its number) a huddle is on in now. */
const onAt = (): number => {
    const conv = plugin.convs.find((c) => c.huddle);
    if (!conv) throw new Error("No huddle is on: chatMock.huddle.show(name) draws one.");
    return Number.parseInt(conv.conv, 16);
};
/** The person starts one in conversation `n`. */
const starts = (n: number): Hex => {
    void plugin.call("call_start", { conv: hex16(n), video: false });
    return current();
};
/** The person and Bob, in the conversation of the two: connected, straight to his device. */
const two = (verified = true): Hex => {
    const call = starts(BOB);
    plugin.answered(call);
    plugin.connected(call, verified);
    rtc.routed("bob", "direct");
    return call;
};
/** The person in the group's huddle with these people: connected. */
const grouped = (people: string[]): Hex => {
    const call = plugin.huddleOn(GROUP, people);
    void plugin.call("call_accept", { call });
    plugin.connected(call);
    return call;
};
/** EACH STATE, by the name the address says it by (`show`): the conversation that is opened (`at`), and what is put there. */
const SHOWS: Record<string, { at: number; put: () => unknown }> = {
    // 1. No huddle: the one control in the conversation's head.
    none: { at: BOB, put: () => undefined },
    // 2. The person started one: it rings the other of a conversation of two; in a group it is on, with nobody else yet.
    ringing: { at: BOB, put: () => starts(BOB) },
    started: { at: GROUP, put: () => starts(GROUP) },
    // 3. Somebody rings the person; and nobody answered in 30 s.
    incoming: { at: BOB, put: () => plugin.rings(BOB) },
    missed: { at: BOB, put: () => plugin.unanswered(plugin.rings(BOB)) },
    // 4. Two people, sound only: verified, and not.
    two: { at: BOB, put: () => rtc.person(two(), "bob", { speaking: true }) },
    "not-verified": { at: BOB, put: () => two(false) },
    // 5. Three and four people with their cameras: one muted, one with the camera off; one sharing a screen.
    three: {
        at: GROUP,
        put: () => {
            const call = grouped(["bob", "carol"]);
            rtc.mine(call, { camera: true });
            rtc.person(call, "bob", { camera: true, speaking: true });
            rtc.person(call, "carol", { camera: true, muted: true });
            rtc.routed("bob", "relayed");
            rtc.routed("carol", "direct");
        },
    },
    four: {
        at: GROUP,
        put: () => {
            const call = grouped(["bob", "carol", far]);
            rtc.mine(call, { camera: true });
            rtc.person(call, "bob", { camera: true });
            rtc.person(call, "carol", { camera: true, muted: true });
            rtc.person(call, far, { speaking: true });
        },
    },
    screen: {
        at: GROUP,
        put: () => {
            const call = grouped(["bob", "carol"]);
            rtc.mine(call, { camera: true });
            rtc.person(call, "bob", { screen: true, speaking: true });
            rtc.person(call, "carol", { camera: true });
        },
    },
    // 6, 7. The group's huddle is on and the person is not in it; and it is full.
    on: { at: GROUP, put: () => plugin.huddleOn(GROUP, ["bob", "carol"]) },
    full: { at: GROUP, put: () => plugin.huddleOn(GROUP, ["bob", "carol", far, "dave"]) },
    // 8. The camera or the microphone cannot be used: Home's setting holds both back; the browser refused one; a browser that shares no screen.
    "devices-off": { at: BOB, put: () => (two(), rtc.devices({ microphone: "not-allowed", camera: "not-allowed" })) },
    "microphone-blocked": { at: BOB, put: () => (two(), rtc.devices({ microphone: "refused" })) },
    "camera-blocked": { at: BOB, put: () => (two(), rtc.devices({ camera: "refused" })) },
    "no-screen": { at: BOB, put: () => (two(), rtc.devices({ screen: "unsupported" })) },
    // 9. The connection: being made; one person lost for now; the person's own network gone.
    connecting: { at: BOB, put: () => plugin.answered(starts(BOB)) },
    dropped: {
        at: GROUP,
        put: () => {
            const call = grouped(["bob", "carol"]);
            rtc.person(call, "bob", { speaking: true });
            rtc.person(call, "carol", { link: "lost" });
        },
    },
    offline: { at: BOB, put: () => rtc.mine(two(), { offline: true }) },
    // 10. In the group's huddle, looking at another conversation: the small bar.
    elsewhere: { at: BOB, put: () => rtc.person(grouped(["bob", "carol"]), "carol", { speaking: true }) },
};
/** Whatever huddle there was is over, and every device can be used again. */
const cleared = () => {
    for (const call of [...plugin.huddles.keys()]) plugin.over(call, "");
    for (const conv of plugin.convs) conv.huddle = null;
    rtc.devices(OK);
    plugin.told();
};
/** Draws the state `name`: what there was of a huddle goes first. The conversation it is in. */
const show = (name: string): Hex => {
    if (!Object.prototype.hasOwnProperty.call(SHOWS, name)) throw new Error(`There is no state "${name}": ${Object.keys(SHOWS).join(", ")}`);
    cleared();
    staged(SHOWS[name].put);
    return hex16(SHOWS[name].at);
};
let settingsOpened = 0;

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
    /** A HUDDLE: a named state drawn, and what the others of it do. (`account`: as the sample names it, "bob", "carol", "dave".) */
    huddle: {
        /** The names of the states (the address's `show`). */
        shows: () => Object.keys(SHOWS),
        /** Draws one of them in place of whatever huddle there was, and opens its conversation. */
        show: (name: string) => void router.navigate(`/c/${show(name)}`),
        /** Bob rings the person. */
        rings: () => void plugin.rings(BOB),
        /** Whom the person rings answers (the connection is made a moment later); declines; does not answer in 30 s. */
        answers: () => {
            const call = current();
            plugin.answered(call);
            setTimeout(() => plugin.huddles.get(call)?.state === "connecting" && plugin.connected(call), CONNECTS);
        },
        declines: () => plugin.declined(current()),
        unanswered: () => plugin.unanswered(current()),
        /** A huddle is on in the group, of these people (the person is not in it). */
        on: (...people: string[]) => void plugin.huddleOn(GROUP, people),
        /** Somebody joins the huddle that is on, or leaves it (the last one leaving ends it). */
        joins: (account: string) => plugin.joins(onAt(), account),
        leaves: (account: string) => plugin.leaves(onAt(), account),
        /** What somebody of the person's huddle sends: that they speak, their sound, their camera, their screen. */
        speaks: (account: string, on = true) => rtc.person(current(), account, { speaking: on }),
        mutes: (account: string, on = true) => rtc.person(current(), account, { muted: on }),
        camera: (account: string, on = true) => rtc.person(current(), account, { camera: on }),
        shares: (account: string, on = true) => rtc.person(current(), account, { screen: on }),
        /** Somebody's connection is lost for now; and is back. */
        drops: (account: string) => rtc.person(current(), account, { link: "lost" }),
        returns: (account: string) => rtc.person(current(), account, { link: "on" }),
        /** The person's own: that they speak; that their network is gone. */
        speaking: (on = true) => rtc.mine(current(), { speaking: on }),
        offline: (on = true) => rtc.mine(current(), { offline: on }),
        /** Whether somebody's part of the call checked against their chat key; and how the connection to them travels ("direct" or "relayed": said only inside "Details"). */
        verified: (account: string, ok = true) => plugin.verifies(current(), account, ok),
        routed: (account: string, route: "direct" | "relayed") => rtc.routed(account, route),
        /** What this device may use: each of `microphone`, `camera`, `screen` is "ok", "not-allowed" (Home's setting), "refused" (the browser) or "unsupported". */
        devices: (patch: Partial<Devices>) => rtc.devices(patch),
        /** What the person pressed of the media, in order; and how often the way to Home's setting. */
        pressed: () => [...rtc.pressed],
        settingsOpened: () => settingsOpened,
    },
};
declare global {
    interface Window {
        chatMock: typeof chatMock;
    }
}
window.chatMock = chatMock;

// ---- the page ----
// (Dark or light: what the address says, else the browser's own setting.)
const scheme = address.get("scheme");
document.documentElement.classList.toggle("dark", scheme === "dark" || (scheme !== "light" && window.matchMedia("(prefers-color-scheme: dark)").matches));

// THE STATE THE ADDRESS NAMES: its conversation is the one opened (where the address opens no other place), and the
// state is put there once the page hears the plugin's `call` events.
const shown = address.get("show");
if (shown !== null && Object.prototype.hasOwnProperty.call(SHOWS, shown)) {
    if (location.hash.length <= 2) location.hash = `#/c/${hex16(SHOWS[shown].at)}`;
    plugin.heard = () => void show(shown);
}
const router = createHashRouter(routes);
const none = { read: async () => ({ kind: "none" as const }), save: async () => undefined };
createRoot(document.getElementById("root")!).render(
    <StrictMode>
        <App plugin={plugin} reads={plugin} rtc={rtc} router={router} seeds={() => none} onProceed={() => undefined} onMediaSettings={() => void settingsOpened++} />
    </StrictMode>,
);
