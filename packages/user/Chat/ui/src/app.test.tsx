// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at its API (test/fake-plugin.ts),
// and an rtc module that only writes down
// what was pressed: what each screen draws from the plugin's answers, what
// a press becomes as a call of the plugin, and that the page reads again
// when the plugin says something changed.
import fs from "node:fs";
import path from "node:path";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { createMemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { DRAFT_MS } from "@/components/composer";
import { WORDS_A_MANAGER_READS } from "@/components/fields";
import { REACTIONS } from "@/components/message";
import { THREAD_MAX, THREAD_PAGE } from "@/hooks/use-chat";
import { PENDING_MS } from "@/keys";
import { ATTACHMENT_CAP } from "@/lib/attachments";
import type { CallLine, Hex } from "@/plugin";
import { NO_MEDIA } from "@/rtc/media";
import { type CallMedia, type MediaRefusal, MediaRefused, type Rtc } from "@/rtc/types";
import { DAY, FakePlugin, NO_ROOM, NOON, hex16, pictureHash } from "@/test/fake-plugin";

import { App, type Router, routes } from "./app";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// (No canvas here: what stands in for making a picture small hands the file's own bytes on as WebP, and cannot read a file that is no picture. The ladder of sides and qualities is lib/group-picture.test.ts.)
vi.mock("@/lib/group-picture", async (original) => ({
    ...(await original<typeof import("@/lib/group-picture")>()),
    shrink: async (file: File) => {
        if (!file.type.startsWith("image/")) throw new Error("That file is not a picture this browser can read.");
        return { mime: "image/webp", bytes: new Uint8Array(await file.arrayBuffer()) };
    },
}));

// ------------------------------------------------------------ what stands in

/** The carriers' module: the plugin is told what the buttons mean, and everything pressed is written down. */
const fakeRtc = (plugin: FakePlugin) => {
    const pressed: string[] = [];
    const media = new Map<Hex, CallMedia>();
    const listeners = new Set<() => void>();
    /** How the channel to an account travels, as a test says. */
    const routes = new Map<string, "direct" | "relayed">();
    const of = (call: Hex): CallMedia => media.get(call) ?? NO_MEDIA;
    const set = (call: Hex, patch: Partial<CallMedia>) => {
        media.set(call, { ...of(call), ...patch });
        listeners.forEach((l) => l());
    };
    /** What the microphone and the camera answer, as a test says: a refusal, typed. */
    const refuses: { kind?: MediaRefusal } = {};
    const asked = (video: boolean) => {
        if (refuses.kind) throw new MediaRefused(refuses.kind, video);
    };
    const rtc: Rtc = {
        start: () => () => undefined,
        startCall: async (conv, video) => (asked(video), pressed.push(`start ${video ? "video" : "audio"}`), plugin.call("call_start", { conv, video })),
        accept: async (call, video) => (asked(video), void pressed.push(`accept ${call} ${video ? "video" : "audio"}`)),
        decline: async (call) => void pressed.push(`decline ${call}`),
        hangup: async (call) => void pressed.push(`hangup ${call}`),
        setMuted: (call, muted) => (pressed.push(`muted ${muted}`), set(call, { muted })),
        setCamera: async (call, camera) => (camera && asked(true), pressed.push(`camera ${camera}`), set(call, { camera })),
        switchCamera: async () => void pressed.push("flip"),
        setOutput: (call, output) => (pressed.push(`output ${output}`), set(call, { output })),
        media: of,
        route: (account) => routes.get(account) ?? null,
        subscribe: (listener) => (listeners.add(listener), () => void listeners.delete(listener)),
    };
    const routed = (account: string, route: "direct" | "relayed") => {
        routes.set(account, route);
        listeners.forEach((l) => l());
    };
    return { rtc, pressed, set, routed, refuses };
};

let root: Root;
let router: Router;
let narrow = false;

const settle = async (rounds = 20) => {
    for (let i = 0; i < rounds; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const wait = (ms: number) => act(async () => { await new Promise((done) => setTimeout(done, ms)); });

/** The dock, as the page is given it: what it was asked, and its answer about being reached while closed. */
const dockSaid = { settings: 0, reached: true, rings: true };
const dockPort = {
    settings: () => void dockSaid.settings++,
    reachesClosed: async () => dockSaid.reached,
    ringAllowed: async () => dockSaid.rings,
    // (The page under test is shown: a call rings by its own sheet, and the dock is asked nothing. rtc/dock-ring.test.ts has the rest.)
    ring: { visible: () => true, start: async () => "not-allowed", stop: () => undefined },
    onVisibility: () => () => undefined,
};

type Shown = { pressed: string[]; setMedia: (call: Hex, patch: Partial<CallMedia>) => void; routed: (account: string, route: "direct" | "relayed") => void; signIn: ReturnType<typeof vi.fn>; refuses: { kind?: MediaRefusal } };
const openedFiles = vi.fn();
const show = async (plugin: FakePlugin, path = "/", more: { ownTab?: boolean; noDock?: boolean } = {}): Promise<Shown> => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    router = createMemoryRouter(routes, { initialEntries: [path] });
    const { rtc, pressed, set, routed, refuses } = fakeRtc(plugin);
    const signIn = vi.fn();
    await act(async () => root.render(<App plugin={plugin} rtc={rtc} router={router} ownTab={more.ownTab ?? false} onSignIn={signIn} onProceed={() => undefined} openFiles={openedFiles} dockPort={more.ownTab || more.noDock ? null : dockPort} />));
    await settle();
    return { pressed, setMedia: set, routed, signIn, refuses };
};

const text = (within: Element | null = document.body) => (within?.textContent ?? "").replace(/\s+/g, " ").trim();
const find = <T extends HTMLElement = HTMLElement>(id: string, within: ParentNode = document) => within.querySelector<T>(`[data-testid="${id}"]`);
const all = <T extends HTMLElement = HTMLElement>(id: string, within: ParentNode = document) => Array.from(within.querySelectorAll<T>(`[data-testid="${id}"]`));
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};
const button = (label: string, within: ParentNode = document) => Array.from(within.querySelectorAll("button")).find((b) => b.textContent?.trim() === label);
const labelled = (label: string, within: ParentNode = document) => within.querySelector<HTMLElement>(`[aria-label="${label}"]`);
const type = async (input: HTMLInputElement | HTMLTextAreaElement | null, value: string) => {
    expect(input).toBeTruthy();
    await act(async () => {
        const proto = input instanceof window.HTMLTextAreaElement ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(input, value);
        input!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const key = async (el: Element | null, init: KeyboardEventInit) => {
    await act(async () => { el!.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init })); });
    await settle();
};
const choose = async (...files: File[]) => {
    const input = find<HTMLInputElement>("file-input")!;
    Object.defineProperty(input, "files", { value: files, configurable: true });
    await act(async () => { input.dispatchEvent(new Event("change", { bubbles: true })); });
    await settle();
};
const choosePicture = async (file: File) => {
    const input = find<HTMLInputElement>("picture-input")!;
    Object.defineProperty(input, "files", { value: [file], configurable: true });
    await act(async () => { input.dispatchEvent(new Event("change", { bubbles: true })); });
    await settle();
};
const go = async (path: string) => {
    await act(async () => { await router.navigate(path); });
    await settle();
};
const say = async <T,>(run: () => T) => {
    await act(async () => { run(); });
    await settle();
};
const rowsOf = () => all("conv-row").map((row) => row.dataset.conv);
const row = (n: number) => document.querySelector<HTMLElement>(`[data-testid="conv-row"][data-conv="${hex16(n)}"]`);
const bubbles = () => all("message");
const bubble = (id: Hex) => document.querySelector<HTMLElement>(`[data-testid="message"][data-mid="${id}"]`);
const composer = () => find<HTMLTextAreaElement>("composer-text");
const accountsIn = (within: Element | null) => Array.from(within?.querySelectorAll<HTMLElement>("[data-account]") ?? [], (el) => el.dataset.account);

/** alice, with her keys, who knows bob ("Bobby"), carol and dave (who has not signed in yet); erin is an account she does not know. */
const alice = () =>
    new FakePlugin("alice")
        .ready()
        .contact("bob", "Bobby", "Robert Stone", true, "/avatar/bob")
        .contact("carol", "", "Carol Jones")
        .contact("dave", "", "", false)
        .account("erin", "Erin Vale")
        .account("frank", "", false);

/** bob (a day ago and today), a group, and carol with nothing new. */
const talking = () => {
    const plugin = alice().dm(1, "bob").dm(2, "carol").group(3, "Garden", ["alice", "bob", "carol"]);
    plugin.say(2, "carol", "see you then", NOON - 3 * DAY);
    plugin.say(3, "carol", "who brings the spade?", NOON - 2 * DAY);
    plugin.say(1, "bob", "are you there?", NOON - DAY);
    plugin.say(1, "alice", "yes", NOON - DAY + 60_000, { state: "read" });
    plugin.say(1, "bob", "lunch?", NOON - 5000);
    plugin.say(1, "bob", "at one", NOON - 4000);
    plugin.convs[1].read_to = NOON;
    return plugin;
};

const made: string[] = [];
const revoked: string[] = [];

beforeEach(() => {
    document.body.innerHTML = "";
    narrow = false;
    made.length = revoked.length = 0;
    vi.useFakeTimers({ toFake: ["Date"], now: NOON });
    window.matchMedia = ((query: string) => ({ matches: narrow, media: query, addEventListener: () => undefined, removeEventListener: () => undefined })) as unknown as typeof window.matchMedia;
    URL.createObjectURL = (blob: Blob) => (made.push(`blob:test/${made.length}.${blob.type}.${blob.size}`), made.at(-1)!);
    URL.revokeObjectURL = (url: string) => void revoked.push(url);
});
afterEach(async () => {
    await act(async () => root?.unmount());
    vi.useRealTimers();
});

// ------------------------------------------------------------------ the list

describe("the list", () => {
    it("draws the plugin's lines, the newest first, with what is unread", async () => {
        const plugin = talking();
        plugin.online.add("bob");
        plugin.convs[1].waiting = true;
        await show(plugin);
        expect(rowsOf()).toEqual([hex16(1), hex16(3), hex16(2)]);
        expect(plugin.made("conversations")[0]).toEqual({ page: { first: 50, after: null, last: null, before: null } });
        expect(text(find("unread", row(1)!))).toBe("3");
        expect(text(find("unread", row(3)!))).toBe("1");
        expect(find("unread", row(2)!)).toBeNull();
        expect(text(row(1))).toContain("Bobby");
        expect(text(row(1))).toContain("at one");
        // The picture Profiles has for bob, asked for through this page's own host; the dot of somebody online.
        expect(find<HTMLImageElement>("picture", row(1)!)!.getAttribute("src")).toBe("/proxy/profiles/avatar/bob");
        expect(find("online", row(1)!)).toBeTruthy();
        expect(find("online", row(2)!)).toBeNull();
        expect(find("waiting", row(2)!)).toBeTruthy();
        expect(find("waiting", row(1)!)).toBeNull();
        // A group's last line says who wrote it, as an account.
        expect(accountsIn(row(3))).toEqual(["carol"]);
    });

    it("is read again when the plugin says a conversation changed", async () => {
        const plugin = talking();
        await show(plugin);
        await say(() => {
            plugin.say(2, "carol", "new plan", NOON + 1000);
            plugin.emit("changed", { conv: hex16(2) });
        });
        expect(rowsOf()).toEqual([hex16(2), hex16(1), hex16(3)]);
        expect(text(find("unread", row(2)!))).toBe("1");
    });

    it("says so when there is nothing yet", async () => {
        await show(alice());
        expect(text(find("list-empty"))).toContain("No conversations yet");
        expect(find("nothing")).toBeTruthy();
    });
});

// ----------------------------------------------------------- a conversation

describe("a conversation", () => {
    it("says what a message waits for in the note's own words when it waits for somebody to sign in, and after the state's word otherwise", async () => {
        const plugin = talking();
        plugin.say(1, "alice", "for later", NOON - 20, { state: "waiting", note: "Waiting for @bob to sign in. This waits on this device and is sent when they do." });
        plugin.say(1, "alice", "by the channel", NOON - 10, { state: "waiting", note: "the direct channel is being made" });
        await show(plugin, `/c/${hex16(1)}`);
        const mine = bubbles().filter((b) => b.classList.contains("mine"));
        expect(mine.slice(-2).map((b) => text(find("state", b)))).toEqual(["Waiting for @bob to sign in. This waits on this device and is sent when they do.", "Waiting: the direct channel is being made"]);
    });

    it("marks it read when opened and draws the bubbles under their days, each with how far it got", async () => {
        const plugin = talking();
        const states = ["sending", "waiting", "sent", "delivered", "read", "failed"] as const;
        states.forEach((state, i) => plugin.say(1, "alice", `mine ${state}`, NOON - 3000 + i, { state, note: state === "failed" ? "bob did not sign in in 30 days, so this was never sent" : "" }));
        await show(plugin, `/c/${hex16(1)}`);
        expect(plugin.made("mark_read")).toContainEqual({ conv: hex16(1) });
        expect(plugin.made("messages")[0]).toEqual({ conv: hex16(1), page: { first: null, after: null, last: THREAD_PAGE, before: null } });
        // Read: the list beside it has no count for bob any more.
        expect(find("unread", row(1)!)).toBeNull();
        expect(all("day").map((d) => text(d))).toEqual(["Yesterday", "Today"]);
        expect(bubbles().map((b) => text(b.querySelector(".text")))).toEqual(["are you there?", "yes", "lunch?", "at one", ...states.map((s) => `mine ${s}`)]);
        const mine = bubbles().filter((b) => b.classList.contains("mine"));
        expect(mine.map((b) => b.dataset.state)).toEqual(["read", ...states]);
        expect(mine.slice(1).map((b) => text(find("state", b)))).toEqual(["Sending", "Waiting", "Sent", "Delivered", "Read", "Not sent: bob did not sign in in 30 days, so this was never sent"]);
        // Somebody else's bubble says no state.
        expect(find("state", bubbles()[0])).toBeNull();
        expect(text(find("conv-title"))).toBe("Bobby");
        expect(accountsIn(document.querySelector(".conv-head"))).toEqual(["bob"]);
    });

    it("sends what was written, and the bubble goes from sending to sent when the plugin says it changed", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await type(composer(), "on my way");
        await press(find("send"));
        expect(plugin.made("send_text")).toEqual([{ conv: hex16(1), text: "on my way", reply_to: null, attachments: [] }]);
        expect(composer()!.value).toBe("");
        const sent = plugin.conv(hex16(1)).messages.at(-1)!;
        expect(bubble(sent.id)!.dataset.state).toBe("sending");
        expect(text(find("state", bubble(sent.id)!))).toBe("Sending");
        await say(() => {
            sent.state = "sent";
            plugin.emit("changed", { conv: hex16(1) });
        });
        expect(bubble(sent.id)!.dataset.state).toBe("sent");
        await say(() => {
            sent.state = "delivered";
            plugin.emit("changed", { conv: hex16(1) });
        });
        expect(text(find("state", bubble(sent.id)!))).toBe("Delivered");
    });

    it("sends with Enter and makes a line with Shift+Enter on a wide frame; on a phone Enter makes a line", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await type(composer(), "one");
        await key(composer(), { key: "Enter", shiftKey: true });
        expect(plugin.made("send_text")).toEqual([]);
        await key(composer(), { key: "Enter" });
        expect(plugin.made("send_text").map((s) => s.text)).toEqual(["one"]);
        await act(async () => root.unmount());
        narrow = true;
        await show(plugin, `/c/${hex16(1)}`);
        await type(composer(), "two");
        await key(composer(), { key: "Enter" });
        expect(plugin.made("send_text").map((s) => s.text)).toEqual(["one"]);
        await press(find("send"));
        expect(plugin.made("send_text").map((s) => s.text)).toEqual(["one", "two"]);
    });

    it("keeps what was written when the plugin refuses, and says why", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        const call = plugin.call.bind(plugin);
        plugin.call = ((method: string, args: never) => (method === "send_text" ? Promise.reject(new Error("that is too large to send.")) : call(method as "status", args))) as typeof plugin.call;
        await type(composer(), "hello?");
        await press(find("send"));
        expect(text(find("composer-error"))).toBe("that is too large to send.");
        expect(composer()!.value).toBe("hello?");
    });

    it("replies: the bar above the text, `reply_to` in the call, and the quote in the bubble that jumps to what it answers", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        const lunch = plugin.conv(hex16(1)).messages.find((m) => m.text === "lunch?")!;
        await press(find("message-more", bubble(lunch.id)!));
        await press(button("Reply", bubble(lunch.id)!));
        expect(text(find("reply-bar"))).toContain("lunch?");
        await type(composer(), "yes please");
        await press(find("send"));
        expect(plugin.made("send_text")[0]).toEqual({ conv: hex16(1), text: "yes please", reply_to: lunch.id, attachments: [] });
        expect(find("reply-bar")).toBeNull();
        const answer = plugin.conv(hex16(1)).messages.at(-1)!;
        const quote = find("reply-quote", bubble(answer.id)!)!;
        expect(text(quote)).toBe("lunch?");
        const seen = vi.fn();
        bubble(lunch.id)!.scrollIntoView = seen;
        await press(quote);
        expect(seen).toHaveBeenCalled();
        expect(bubble(lunch.id)!.classList.contains("found")).toBe(true);
    });

    it("a reply can be dropped before it is sent", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        const lunch = plugin.conv(hex16(1)).messages.find((m) => m.text === "lunch?")!;
        await press(find("message-more", bubble(lunch.id)!));
        await press(button("Reply", bubble(lunch.id)!));
        await press(labelled("Do not reply"));
        await type(composer(), "hm");
        await press(find("send"));
        expect(plugin.made("send_text")[0].reply_to).toBeNull();
    });

    it("adds and removes a reaction, counts them and says who", async () => {
        const plugin = talking();
        const lunch = plugin.conv(hex16(1)).messages.find((m) => m.text === "lunch?")!;
        lunch.reactions = [{ emoji: REACTIONS[0], by: ["bob"] }];
        await show(plugin, `/c/${hex16(1)}`);
        const chip = () => all("reaction", bubble(lunch.id)!);
        expect(chip().map((c) => text(c))).toEqual([`${REACTIONS[0]} 1`]);
        expect(chip()[0].getAttribute("aria-pressed")).toBe("false");
        // Mine on top of bob's, by the chip itself.
        await press(chip()[0]);
        expect(plugin.made("react")).toEqual([{ conv: hex16(1), target: lunch.id, emoji: REACTIONS[0], on: true }]);
        expect(text(chip()[0])).toBe(`${REACTIONS[0]} 2`);
        expect(chip()[0].getAttribute("aria-pressed")).toBe("true");
        // Another one, from the fixed set.
        await press(find("message-more", bubble(lunch.id)!));
        expect(Array.from(find("message-actions")!.querySelectorAll(".emoji"), (e) => e.textContent)).toEqual(REACTIONS);
        await press(labelled(`React ${REACTIONS[1]}`));
        expect(plugin.made("react")[1]).toEqual({ conv: hex16(1), target: lunch.id, emoji: REACTIONS[1], on: true });
        expect(chip().map((c) => text(c))).toEqual([`${REACTIONS[0]} 2`, `${REACTIONS[1]} 1`]);
        // Who: accounts, as accounts.
        await press(find("reactions-who", bubble(lunch.id)!));
        expect(accountsIn(find("reactions-by", bubble(lunch.id)!))).toEqual(["bob", "alice", "alice"]);
        // Mine off again.
        await press(chip()[0]);
        expect(plugin.made("react")[2]).toEqual({ conv: hex16(1), target: lunch.id, emoji: REACTIONS[0], on: false });
        expect(chip().map((c) => text(c))).toEqual([`${REACTIONS[0]} 1`, `${REACTIONS[1]} 1`]);
    });

    it("deletes a message for me, after asking once more", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        const lunch = plugin.conv(hex16(1)).messages.find((m) => m.text === "lunch?")!;
        await press(find("message-more", bubble(lunch.id)!));
        await press(button("Delete for me", bubble(lunch.id)!));
        expect(plugin.made("delete_for_me")).toEqual([]);
        await press(button("Delete it on my devices", bubble(lunch.id)!));
        expect(plugin.made("delete_for_me")).toEqual([{ conv: hex16(1), id: lunch.id }]);
        expect(bubble(lunch.id)).toBeNull();
        expect(bubbles().map((b) => text(b.querySelector(".text")))).not.toContain("lunch?");
    });

    it("gives the draft to the plugin a moment after the last key, and has it back when the conversation is opened again", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await type(composer(), "I will be la");
        await type(composer(), "I will be late");
        expect(plugin.made("set_draft")).toEqual([]);
        await wait(DRAFT_MS + 60);
        expect(plugin.made("set_draft")).toEqual([{ conv: hex16(1), text: "I will be late" }]);
        // Left before the moment passed: given at once.
        await type(composer(), "I will be late, sorry");
        await go(`/c/${hex16(2)}`);
        expect(plugin.made("set_draft").at(-1)).toEqual({ conv: hex16(1), text: "I will be late, sorry" });
        expect(composer()!.value).toBe("");
        await go(`/c/${hex16(1)}`);
        expect(composer()!.value).toBe("I will be late, sorry");
        // A reload: the page has nothing of its own, the plugin has the draft.
        await act(async () => root.unmount());
        await show(plugin, `/c/${hex16(1)}`);
        expect(composer()!.value).toBe("I will be late, sorry");
    });

    it("takes the draft another device of the account wrote, unless something is being typed here", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        expect(composer()!.value).toBe("");
        await say(() => {
            plugin.conv(hex16(1)).draft = "from my phone";
            plugin.emit("changed", { conv: hex16(1) });
        });
        expect(composer()!.value).toBe("from my phone");
        // Typed here and not given to the plugin yet: what the other device wrote meanwhile does not replace it.
        await type(composer(), "from my phone, and more");
        await say(() => {
            plugin.conv(hex16(1)).draft = "something else";
            plugin.emit("changed", { conv: hex16(1) });
        });
        expect(composer()!.value).toBe("from my phone, and more");
    });

    it("says Direct in the conversation's head while every other member has a verified channel, Relayed where a server carries it, and nothing otherwise", async () => {
        const plugin = talking();
        const shown = await show(plugin, `/c/${hex16(1)}`);
        expect(find("route")).toBeNull();
        await say(() => {
            plugin.direct.add("bob");
            plugin.emit("changed", { conv: hex16(1) });
        });
        expect(text(find("route"))).toBe("Direct");
        await say(() => shown.routed("bob", "relayed"));
        expect(text(find("route"))).toBe("Relayed");
        await say(() => {
            plugin.direct.delete("bob");
            plugin.emit("changed", { conv: hex16(1) });
        });
        expect(find("route")).toBeNull();
    });

    it("tells the other side that somebody types, and that they stopped when it is sent", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await type(composer(), "h");
        await type(composer(), "hi");
        expect(plugin.made("typing")).toEqual([{ conv: hex16(1), on: true }]);
        await press(find("send"));
        expect(plugin.made("typing")).toEqual([{ conv: hex16(1), on: true }, { conv: hex16(1), on: false }]);
    });

    it("shows who is typing from the plugin's event, for this conversation only", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}`);
        expect(find("typing")).toBeNull();
        await say(() => plugin.emit("typing", { conv: hex16(1), account: "bob", on: true }));
        expect(find("typing")).toBeNull();
        await say(() => plugin.emit("typing", { conv: hex16(3), account: "carol", on: true }));
        expect(text(find("typing"))).toBe("@carol is typing…");
        expect(accountsIn(find("typing"))).toEqual(["carol"]);
        await say(() => plugin.emit("typing", { conv: hex16(3), account: "bob", on: true }));
        expect(text(find("typing"))).toBe("@carol, @bob are typing…");
        await say(() => {
            plugin.emit("typing", { conv: hex16(3), account: "carol", on: false });
            plugin.emit("typing", { conv: hex16(3), account: "bob", on: false });
        });
        expect(find("typing")).toBeNull();
    });

    it("draws the conversation's own lines: a group's changes, a call, changed safety info", async () => {
        const plugin = alice().group(3, "Garden", ["alice", "bob", "carol"], "bob");
        plugin.say(3, "bob", "Garden", NOON - 9000, { kind: "group", note: "created" });
        plugin.say(3, "bob", "carol erin", NOON - 8000, { kind: "group", note: "added" });
        plugin.say(3, "bob", "erin", NOON - 7000, { kind: "group", note: "removed" });
        plugin.say(3, "carol", "", NOON - 6000, { kind: "group", note: "left" });
        plugin.say(3, "alice", "Allotment", NOON - 5000, { kind: "group", note: "renamed" });
        plugin.say(3, "bob", "video 0", NOON - 4000, { kind: "call", note: "missed" });
        plugin.say(3, "alice", "voice 0", NOON - 3000, { kind: "call", note: "no-answer" });
        plugin.say(3, "carol", "", NOON - 2000, { kind: "safety" });
        await show(plugin, `/c/${hex16(3)}`);
        const lines = all("system-line");
        expect(lines.map((l) => text(l).replace(/ \d\d:\d\d$/, ""))).toEqual([
            "@bob created the group “Garden”",
            "@bob added @carol and @erin",
            "@bob removed @erin",
            "@carol left the group",
            "You named the group “Allotment”",
            "Missed video call",
            "No answer to your call",
            "The safety info of @carol changed",
        ]);
        expect(accountsIn(lines[1])).toEqual(["bob", "carol", "erin"]);
        expect(bubbles()).toEqual([]);
    });

    it("says in a group who wrote each message, as an account; and never makes an account of what somebody wrote", async () => {
        const plugin = talking();
        plugin.say(3, "bob", "ask @carol or @root", NOON - 1000);
        await show(plugin, `/c/${hex16(3)}`);
        const [first, second] = bubbles();
        expect(accountsIn(first)).toEqual(["carol"]);
        expect(accountsIn(second)).toEqual(["bob"]);
        expect(second.querySelector(".text")!.querySelector("[data-account]")).toBeNull();
        expect(text(second.querySelector(".text"))).toBe("ask @carol or @root");
        expect(text(document.querySelector(".conv-head"))).toContain("3 members");
    });

    it("shows that safety info changed until it is acknowledged", async () => {
        const plugin = talking();
        plugin.convs[0].safety_changed = true;
        await show(plugin, `/c/${hex16(1)}`);
        expect(text(find("safety-banner"))).toContain("Safety info changed for @bob");
        expect(labelled("Safety info changed", row(1)!)).toBeTruthy();
        await press(button("Acknowledge"));
        expect(plugin.made("acknowledge_safety")).toEqual([{ conv: hex16(1) }]);
        expect(find("safety-banner")).toBeNull();
    });

    it("reads earlier messages a page at a time with the plugin's cursors, and never draws more than the bound", async () => {
        const plugin = alice().dm(1, "bob");
        for (let i = 0; i < 300; i++) plugin.say(1, i % 2 ? "bob" : "alice", `line ${i}`, NOON - (300 - i) * 1000);
        await show(plugin, `/c/${hex16(1)}`);
        expect(bubbles()).toHaveLength(THREAD_PAGE);
        expect(text(bubbles().at(-1)!.querySelector(".text"))).toBe("line 299");
        expect(find("latest")).toBeNull();
        await press(find("earlier"));
        expect(plugin.made("messages").at(-1)).toEqual({ conv: hex16(1), page: { first: null, after: null, last: THREAD_PAGE, before: "260" } });
        expect(bubbles()).toHaveLength(2 * THREAD_PAGE);
        expect(text(bubbles()[0].querySelector(".text"))).toBe("line 220");
        for (let i = 0; i < 4; i++) await press(find("earlier"));
        // 240 read: the 40 newest are not drawn any more, and there is a way back to them.
        expect(bubbles()).toHaveLength(THREAD_MAX);
        expect(text(bubbles()[0].querySelector(".text"))).toBe("line 60");
        expect(text(bubbles().at(-1)!.querySelector(".text"))).toBe("line 259");
        // A change while the window is moved up: the same rows are read again.
        await say(() => plugin.emit("changed", { conv: hex16(1) }));
        expect(bubbles()).toHaveLength(THREAD_MAX);
        expect(text(bubbles()[0].querySelector(".text"))).toBe("line 60");
        await press(find("latest"));
        expect(bubbles()).toHaveLength(THREAD_PAGE);
        expect(text(bubbles().at(-1)!.querySelector(".text"))).toBe("line 299");
        for (const asked of plugin.made("messages")) expect((asked.page as { last: number }).last).toBeLessThanOrEqual(100);
    });

    it("offers to try a message again that was not sent", async () => {
        const plugin = talking();
        const failed = plugin.say(1, "alice", "did this go?", NOON - 100, { state: "failed", note: "not enough fuel" });
        await show(plugin, `/c/${hex16(1)}`);
        expect(all("retry")).toHaveLength(1);
        await press(find("retry", bubble(failed.id)!));
        expect(plugin.made("retry")).toEqual([{ conv: hex16(1), id: failed.id }]);
        expect(bubble(failed.id)!.dataset.state).toBe("sending");
        expect(find("retry")).toBeNull();
    });

    it("has no composer and no call in a group the account left", async () => {
        const plugin = talking();
        plugin.convs[2].left = true;
        await show(plugin, `/c/${hex16(3)}`);
        expect(text(find("left-bar"))).toContain("You are no longer in this group.");
        expect(find("composer")).toBeNull();
        expect(find("call-audio")).toBeNull();
        expect(bubbles()).toHaveLength(1);
        await press(find("open-info"));
        expect(find("members-add")).toBeNull();
        expect(find("group-leave")).toBeNull();
        expect(all("member-remove")).toEqual([]);
    });

    it("does the plugin's waiting work when the plugin asks, and once at the start if some waits", async () => {
        const plugin = talking();
        plugin.pending = 2;
        await show(plugin);
        expect(plugin.made("sync")).toHaveLength(1);
        await say(() => plugin.emit("sync_wanted", {}));
        expect(plugin.made("sync")).toHaveLength(2);
        await act(async () => root.unmount());
        const quiet = talking();
        await show(quiet);
        expect(quiet.made("sync")).toEqual([]);
    });

    it("says so for an address that names no conversation", async () => {
        const plugin = talking();
        await show(plugin, "/c/nonsense");
        expect(text(find("conversation-missing"))).toContain("There is no such conversation.");
        await go(`/c/${hex16(77)}`);
        expect(text(find("conversation-missing"))).toContain("There is no such conversation.");
    });
});

// ------------------------------------------------------------- attachments

describe("attachments", () => {
    const file = (name: string, size: number, mime: string) => new File([new Uint8Array(size).fill(7)], name, { type: mime });

    it("says the caps, and refuses a file over them with a sentence", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        expect(text(find("caps"))).toContain("up to 250 KB a message");
        await choose(file("holiday.mov", ATTACHMENT_CAP + 1, "video/quicktime"));
        expect(text(find("composer-error"))).toBe('"holiday.mov" is too large to send: a message can carry at most 250 KB of pictures and files. Larger files are not supported yet.');
        expect(find("picked")).toBeNull();
        expect(find<HTMLButtonElement>("send")!.disabled).toBe(true);
        // Two that fit one by one and not together.
        await choose(file("a.bin", 200 * 1024, "application/octet-stream"), file("b.bin", 100 * 1024, "application/octet-stream"));
        expect(text(find("composer-error"))).toBe('"b.bin" does not fit: together the attachments of one message can be at most 250 KB.');
        expect(text(find("picked"))).toContain("a.bin");
        expect(text(find("picked"))).not.toContain("b.bin");
        expect(text(find("picked"))).toContain("delivered when they are online");
        expect(plugin.made("send_text")).toEqual([]);
    });

    it("takes at most eight attachments for one message", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await choose(...Array.from({ length: 9 }, (_, i) => file(`p${i}.png`, 10, "image/png")));
        expect(text(find("composer-error"))).toBe('"p8.png" was left out: a message can carry at most 8 attachments.');
        expect(find("picked")!.querySelectorAll("button")).toHaveLength(8);
    });

    it("sends what fits as bytes in hex, and draws a picture from the plugin's bytes through an address that is given back", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await choose(new File([new Uint8Array([1, 2, 255])], "dot.png", { type: "image/png" }), new File([new Uint8Array([9, 8])], "notes.txt", { type: "text/plain" }));
        expect(text(find("picked"))).toContain("dot.png");
        await press(find("send"));
        expect(plugin.made("send_text")).toEqual([
            { conv: hex16(1), text: "", reply_to: null, attachments: [{ name: "dot.png", mime: "image/png", bytes: "0102ff" }, { name: "notes.txt", mime: "text/plain", bytes: "0908" }] },
        ]);
        expect(find("picked")).toBeNull();
        const sent = plugin.conv(hex16(1)).messages.at(-1)!;
        expect(plugin.made("attachment")).toEqual([{ conv: hex16(1), id: sent.id, index: 0 }]);
        const picture = find<HTMLImageElement>("attachment-picture", bubble(sent.id)!)!;
        expect(picture.getAttribute("src")).toBe("blob:test/0.image/png.3");
        expect(text(find("attachment-file", bubble(sent.id)!))).toContain("notes.txt");
        expect(text(find("attachment-file", bubble(sent.id)!))).toContain("2 B");
        // Saved when asked: the file's bytes, then.
        await press(labelled("Save notes.txt"));
        expect(plugin.made("attachment")[1]).toEqual({ conv: hex16(1), id: sent.id, index: 1 });
        // The picture's address is given back when the conversation goes.
        expect(revoked).toEqual([]);
        await go("/");
        expect(revoked).toEqual(["blob:test/0.image/png.3"]);
    });
});

// ---------------------------------------------------------------- requests

describe("a request", () => {
    const asked = () => {
        const plugin = talking().dm(9, "erin", { request: true });
        plugin.say(9, "erin", "hello, I found your account", NOON - 500, { attachments: [{ index: 0, name: "me.png", mime: "image/png", size: 3 }], bytes: ["010203"] });
        return plugin;
    };

    it("is listed apart, with the sender and the text only, and is not counted or marked read", async () => {
        const plugin = asked();
        await show(plugin);
        expect(rowsOf()).not.toContain(hex16(9));
        const request = find("request-row")!;
        expect(text(request)).toContain("Erin Vale");
        expect(accountsIn(request)).toEqual(["erin"]);
        expect(text(request)).toContain("hello, I found your account");
        expect(text(request)).not.toContain("me.png");
        await press(request.querySelector("a"));
        // Opened: the text, no attachment, no composer, nothing asked of the plugin for the bytes, not marked read.
        expect(bubbles().map((b) => text(b.querySelector(".text")))).toEqual(["hello, I found your account"]);
        expect(find("attachment-picture")).toBeNull();
        expect(find("composer")).toBeNull();
        expect(find("message-more")).toBeNull();
        expect(find("call-audio")).toBeNull();
        expect(plugin.made("attachment")).toEqual([]);
        expect(plugin.made("mark_read")).toEqual([]);
        expect(text(find("request-bar"))).toContain("@erin is not in your contacts");
    });

    it("draws no attachment of a request even if the plugin's line names one", async () => {
        const plugin = asked();
        const call = plugin.call.bind(plugin);
        // A plugin that tells of the attachment anyway.
        plugin.call = (async (method: string, args: never) => {
            const answer = await call(method as "status", args);
            if (method === "messages") (answer as unknown as { edges: { node: { attachments: unknown[] } }[] }).edges[0].node.attachments = [{ index: 0, name: "me.png", mime: "image/png", size: 3 }];
            return answer;
        }) as typeof plugin.call;
        await show(plugin, `/c/${hex16(9)}`);
        expect(bubbles()).toHaveLength(1);
        expect(find("attachment-picture")).toBeNull();
        expect(plugin.made("attachment")).toEqual([]);
    });

    it("moves to the list when accepted, and its attachment is then shown", async () => {
        const plugin = asked();
        await show(plugin);
        await press(button("Accept", find("request-row")!));
        expect(plugin.made("accept_request")).toEqual([{ conv: hex16(9) }]);
        expect(find("requests")).toBeNull();
        expect(rowsOf()[0]).toBe(hex16(9));
        // And it is open: with the picture and the composer.
        expect(find("conversation")!.dataset.conv).toBe(hex16(9));
        expect(find("attachment-picture")).toBeTruthy();
        expect(plugin.made("attachment")).toEqual([{ conv: hex16(9), id: plugin.conv(hex16(9)).messages[0].id, index: 0 }]);
        expect(find("composer")).toBeTruthy();
        expect(plugin.made("mark_read")).toContainEqual({ conv: hex16(9) });
    });

    it("is gone when deleted", async () => {
        const plugin = asked();
        await show(plugin);
        await press(button("Delete", find("request-row")!));
        expect(plugin.made("decline_request")).toEqual([{ conv: hex16(9) }]);
        expect(find("requests")).toBeNull();
        expect(rowsOf()).not.toContain(hex16(9));
    });
});

// ------------------------------------------------------------ new message

describe("a new message", () => {
    const people = () => all("person").map((p) => p.dataset.person);
    const person = (account: string) => document.querySelector<HTMLElement>(`[data-testid="person"][data-person="${account}"]`);

    it("offers the account itself first, then the people it knows with their names; one who has not signed in yet can be written to", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        expect(plugin.made("people")).toContainEqual({ filter: "" });
        expect(people()).toEqual(["alice", "bob", "carol", "dave"]);
        expect(text(person("alice"))).toBe("Notes to self@aliceFor you alone, kept on this device");
        expect(text(person("bob"))).toBe("Bobby@bob");
        expect(text(person("carol"))).toBe("Carol Jones@carol");
        expect(person("dave")!.getAttribute("aria-disabled")).toBeNull();
        expect(text(person("dave"))).toBe("@daveWaiting for @dave to sign in: until then nothing can be sealed to them. You can write now: the message waits on this device and is sent when they do.");
        expect(all("person").map((p) => p.dataset.state)).toEqual(["me", "ready", "ready", "no-key"]);
        expect(accountsIn(find("people"))).toEqual(["alice", "bob", "carol", "dave", "dave"]);
    });

    it("says in plain words which of three things a typed name is", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        const filter = () => find<HTMLInputElement>("people-filter");
        // 1. No such account.
        await type(filter(), "zed");
        expect(people()).toEqual([]);
        expect(text(find("person-gone"))).toBe("No such account: nobody on this network has the account name “zed”. Check the spelling; an account name is typed exactly.");
        expect(find("people-none")).toBeNull();
        expect(find("person-waits")).toBeNull();
        // 2. An account that exists and has not signed in yet: what is true today, and what will happen.
        await type(filter(), "frank");
        expect(people()).toEqual(["frank"]);
        expect(find("person-gone")).toBeNull();
        expect(text(find("person-waits"))).toBe(
            "Waiting for @frank to sign in: until then nothing can be sealed to them. You can write now: the message waits on this device and is sent when they do.",
        );
        expect(person("frank")!.getAttribute("aria-disabled")).toBeNull();
        expect(text()).not.toContain("not an account");
        // 3. Ready: the account, and nothing said about it.
        await type(filter(), "erin");
        expect(people()).toEqual(["erin"]);
        expect(text(person("erin"))).toBe("Erin Vale@erin");
        expect(find("person-waits")).toBeNull();
        expect(find("person-gone")).toBeNull();
        // What cannot be an account name at all.
        await type(filter(), "No Such!");
        expect(people()).toEqual([]);
        expect(text(find("people-none"))).toBe('Nobody in your contacts matches "No Such!", and "No Such!" cannot be an account name.');
    });

    it("writes to an account that has not signed in yet: the message waits, and goes when they do", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        await type(find<HTMLInputElement>("people-filter"), "frank");
        await press(person("frank"));
        expect(plugin.made("open_dm")).toEqual([{ account: "frank" }]);
        const conv = find("conversation")!.dataset.conv!;
        await type(composer(), "welcome, frank");
        await press(find("send"));
        const sent = bubbles().at(-1)!;
        expect(sent.dataset.state).toBe("waiting");
        expect(text(find("state", sent))).toBe("Waiting for @frank to sign in. This waits on this device and is sent when they do.");
        expect(find("retry", sent)).toBeNull();
        expect(find("waiting", document.querySelector(`[data-testid="conv-row"][data-conv="${conv}"]`)!)).toBeTruthy();
        await say(() => plugin.opens("frank"));
        expect(bubbles().at(-1)!.dataset.state).toBe("sent");
        expect(find("waiting", document.querySelector(`[data-testid="conv-row"][data-conv="${conv}"]`)!)).toBeNull();
    });

    it("opens Notes to self from the account's own line: read at once, nobody to call", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        await press(person("alice"));
        expect(plugin.made("open_dm")).toEqual([{ account: "alice" }]);
        expect(text(find("conv-title"))).toBe("Notes to self");
        expect(accountsIn(document.querySelector(".conv-who"))).toEqual(["alice"]);
        expect(text(find("notes-bar"))).toBe("Notes to self: only you read these. They are kept on this device and sent to nobody.");
        expect(find("call-audio")).toBeNull();
        await type(composer(), "dentist on friday");
        await press(find("send"));
        expect(bubbles().at(-1)!.dataset.state).toBe("read");
        const conv = find("conversation")!.dataset.conv!;
        expect(text(document.querySelector(`[data-testid="conv-row"][data-conv="${conv}"] .row-title`))).toBe("Notes to self");
        // Typed by name too.
        await go("/new");
        await type(find<HTMLInputElement>("people-filter"), "alice");
        expect(people()).toEqual(["alice"]);
        expect(find("person-gone")).toBeNull();
    });

    it("narrows by what is typed, and opens the conversation with the one pressed", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        await type(find<HTMLInputElement>("people-filter"), "car");
        expect(plugin.made("people").at(-1)).toEqual({ filter: "car" });
        expect(people()).toEqual(["carol"]);
        await press(person("carol"));
        expect(plugin.made("open_dm")).toEqual([{ account: "carol" }]);
        expect(find("conversation")!.dataset.conv).toBe(hex16(2));
    });

    it("finds an account by its exact name, and starts a conversation that was not there", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        await type(find<HTMLInputElement>("people-filter"), "eri");
        expect(people()).toEqual([]);
        expect(text(find("person-gone"))).toContain("No such account");
        await type(find<HTMLInputElement>("people-filter"), "erin");
        expect(people()).toEqual(["erin"]);
        expect(text(person("erin"))).toBe("Erin Vale@erin");
        await press(person("erin"));
        expect(plugin.made("open_dm")).toEqual([{ account: "erin" }]);
        const conv = find("conversation")!.dataset.conv!;
        expect(plugin.conv(conv).members).toEqual(["alice", "erin"]);
    });
});

// ------------------------------------------------------------------ groups

describe("a group", () => {
    const person = (account: string) => document.querySelector<HTMLElement>(`[data-testid="person"][data-person="${account}"]`);
    const members = () => all("member").map((m) => m.dataset.member);

    const formMembers = () => all("group-member").map((m) => m.dataset.member);

    it("starts with its maker in it, takes people by “+”, and opens on its sheet", async () => {
        const plugin = talking();
        await show(plugin, "/new-group");
        // The maker is there already, as "You", and cannot be taken out. No count, no rule, no "only me".
        expect(formMembers()).toEqual(["alice"]);
        expect(text(find("group-member"))).toBe("You@alice");
        expect(find("group-member-remove")).toBeNull();
        expect(find("group-count")).toBeNull();
        expect(find("group-alone")).toBeNull();
        expect(find("group-full")).toBeNull();
        expect(text(find("new-group"))).not.toMatch(/32|only me|2 to/i);
        expect(text(find("group-create"))).toBe("Create");
        expect(find<HTMLButtonElement>("group-create")!.disabled).toBe(true);
        // The picker comes with "+".
        expect(find("people-filter")).toBeNull();
        expect(text(find("group-add"))).toBe("Add people");
        await press(find("group-add"));
        expect(find("people-filter")).toBeTruthy();
        await type(find<HTMLInputElement>("group-name"), "Book club");
        await press(person("bob"));
        await press(person("carol"));
        // Nobody is put in a group before they have signed in, and the account itself is in it already.
        expect(person("dave")!.getAttribute("aria-disabled")).toBe("true");
        expect(text(person("dave"))).toBe("@daveHas not signed in yet: can be added after they do");
        // (What cannot be pressed does nothing when it is pressed.)
        await press(person("dave"));
        expect(formMembers()).toEqual(["alice", "bob", "carol"]);
        expect(find("person-waits")).toBeNull();
        expect(person("alice")).toBeNull();
        expect(formMembers()).toEqual(["alice", "bob", "carol"]);
        expect(text(document.querySelector('[data-testid="group-member"][data-member="bob"]'))).toBe("Bobby@bob");
        // Taken out again: by its row's own button, or by its tick.
        await press(labelled("Remove @carol"));
        expect(formMembers()).toEqual(["alice", "bob"]);
        await press(person("carol"));
        await press(person("bob"));
        expect(formMembers()).toEqual(["alice", "carol"]);
        await press(person("bob"));
        await press(find("group-create"));
        expect(plugin.made("create_group")).toEqual([{ name: "Book club", members: ["carol", "bob"], picture: null }]);
        expect(find("info")).toBeTruthy();
        expect(members()).toEqual(["alice", "carol", "bob"]);
        expect(text(document.querySelector('[data-member="alice"]'))).toBe("@aliceYouAdmin");
        expect(find<HTMLInputElement>("group-name")!.value).toBe("Book club");
    });

    it("can be created as soon as it has a name: one member is a group, and people are added later", async () => {
        const plugin = talking();
        await show(plugin, "/new-group");
        expect(find<HTMLButtonElement>("group-create")!.disabled).toBe(true);
        await type(find<HTMLInputElement>("group-name"), "   ");
        expect(find<HTMLButtonElement>("group-create")!.disabled).toBe(true);
        await type(find<HTMLInputElement>("group-name"), "Shopping");
        expect(find<HTMLButtonElement>("group-create")!.disabled).toBe(false);
        expect(text(find("group-create"))).toBe("Create");
        await press(find("group-create"));
        expect(plugin.made("create_group")).toEqual([{ name: "Shopping", members: [], picture: null }]);
        // Its sheet: one member, and the way to add people.
        expect(members()).toEqual(["alice"]);
        expect(text(find("group-alone"))).toBe("Only you are in this group. What you write here is kept on this device and sent to nobody.");
        expect(text(find("members-add"))).toBe("Add people");
        // The conversation says so too, and what is written there is simply sent: there is nobody to deliver it to.
        await press(find("info-back"));
        expect(text(find("alone-bar"))).toContain("Only you are in this group. What you write is kept on this device; people you add later see what is written after they join.");
        expect(find("call-audio")).toBeNull();
        await type(composer(), "milk");
        await press(find("send"));
        expect(bubbles().at(-1)!.dataset.state).toBe("sent");
        // Add people: from the conversation's own line, with what the added will and will not see.
        await press(find("alone-add"));
        await press(find("members-add"));
        expect(text(find("members-add-note"))).toBe("31 more can join. They see what is written after they join, not before.");
        expect(person("dave")!.getAttribute("aria-disabled")).toBe("true");
        // ONE primary button, which waits for somebody to be chosen; who is chosen is a chip with its way out.
        expect(find<HTMLButtonElement>("members-add-done")!.disabled).toBe(true);
        expect(find("people-chosen")).toBeNull();
        await press(person("bob"));
        await press(find("members-add-done"));
        expect(plugin.made("add_members")).toEqual([{ conv: plugin.convs.at(-1)!.conv, members: ["bob"] }]);
        expect(members()).toEqual(["alice", "bob"]);
        expect(find("group-alone")).toBeNull();
        await press(find("info-back"));
        expect(find("alone-bar")).toBeNull();
    });

    it("says its cap (32, its maker among them) only when it is reached, and then takes nobody more", async () => {
        const plugin = alice();
        for (let i = 0; i < 40; i++) plugin.contact(`friend${String(i).padStart(2, "0")}`);
        await show(plugin, "/new-group");
        await press(find("group-add"));
        for (let i = 0; i < 30; i++) await press(person(`friend${String(i).padStart(2, "0")}`), );
        expect(find("group-full")).toBeNull();
        expect(text(find("new-group"))).not.toContain("members, you included");
        await press(person("friend30"));
        expect(formMembers()).toHaveLength(32);
        expect(text(find("group-full"))).toBe("A group has at most 32 members, you included.");
        expect(find("group-add")).toBeNull();
        expect(find("people-filter")).toBeNull();
        // One taken out: there is room again.
        await press(labelled("Remove @friend00"));
        expect(find("group-full")).toBeNull();
        expect(find("group-add")).toBeTruthy();
    });

    it("has a picture: chosen when it is made, shown in the list, the conversation and its sheet, and said in the thread", async () => {
        const plugin = talking();
        await show(plugin, "/new-group");
        // The round one is the button; the words say what becomes of what is picked. Nothing to remove yet.
        expect(labelled("Choose a picture for the group")).toBe(find("picture-pick"));
        expect(find<HTMLInputElement>("picture-input")!.accept).toBe("image/*");
        expect(text(find("picture-cap"))).toBe("Made small on this device (128 px, up to 8 KB) and sealed like a message.");
        expect(find("picture-preview")).toBeNull();
        expect(find("picture-remove")).toBeNull();
        // A file that is no picture: said, and nothing is taken.
        await choosePicture(new File(["hello"], "notes.txt", { type: "text/plain" }));
        expect(text(find("picture-error"))).toBe("That file is not a picture this browser can read.");
        expect(find("picture-preview")).toBeNull();
        // A picture: its preview, and it can be removed again.
        await choosePicture(new File([new Uint8Array([1, 2, 3])], "cat.png", { type: "image/png" }));
        expect(find("picture-error")).toBeNull();
        expect(find<HTMLImageElement>("picture-preview")!.getAttribute("src")).toBe("blob:test/0.image/webp.3");
        expect(labelled("Change the group’s picture")).toBeTruthy();
        await press(find("picture-remove"));
        expect(find("picture-preview")).toBeNull();
        expect(revoked).toEqual(["blob:test/0.image/webp.3"]);
        await choosePicture(new File([new Uint8Array([9, 8, 7, 6])], "dog.jpg", { type: "image/jpeg" }));
        await type(find<HTMLInputElement>("group-name"), "Pets");
        await press(find("group-create"));
        expect(plugin.made("create_group")).toEqual([{ name: "Pets", members: [], picture: { mime: "image/webp", bytes: "09080706" } }]);
        // Its sheet shows it (the bytes asked of the plugin once, by the hash its line says), and so does the list.
        const hash = pictureHash("09080706");
        const conv = plugin.convs.at(-1)!.conv;
        expect(plugin.made("group_picture")).toEqual([{ conv }]);
        const drawn = find<HTMLImageElement>("picture-preview", find("info")!)!.getAttribute("src");
        expect(drawn).toMatch(/^blob:test\/\d+\.image\/webp\.4$/);
        const inList = find<HTMLImageElement>("group-picture", document.querySelector(`[data-testid="conv-row"][data-conv="${conv}"]`)!)!;
        expect([inList.getAttribute("src"), inList.dataset.hash]).toEqual([drawn, hash]);
        expect(plugin.made("group_picture")).toHaveLength(1);
        // The conversation: its header, and the line that says who set it.
        await press(find("info-back"));
        expect(find<HTMLImageElement>("group-picture", find("conversation")!)!.getAttribute("src")).toBe(drawn);
        expect(all("system-line").map((l) => text(l).replace(/ \d\d:\d\d$/, ""))).toEqual(["You created the group “Pets”", "You changed the group’s picture"]);
        // A group without one keeps its generated picture.
        expect(find("group-picture", row(3)!)).toBeNull();
        expect(text(find("group-letter", row(3)!))).toBe("G");
    });

    it("lets any member change its picture later, or take it away, from its sheet", async () => {
        // (bob is the admin: alice is a member and no more.)
        const plugin = alice().group(3, "Garden", ["bob", "alice", "carol"], "bob");
        plugin.conv(hex16(3)).picture = { hash: pictureHash("aa"), mime: "image/webp", bytes: "aa" };
        plugin.say(3, "bob", pictureHash("aa"), NOON - 2000, { kind: "group", note: "picture" });
        await show(plugin, `/c/${hex16(3)}/info`);
        const first = find<HTMLImageElement>("picture-preview")!.getAttribute("src");
        expect(first).toMatch(/\.image\/webp\.1$/);
        expect(text(find("picture-choose"))).toBe("Change picture");
        await choosePicture(new File([new Uint8Array([5, 5])], "new.png", { type: "image/png" }));
        expect(plugin.made("set_group_picture")).toEqual([{ conv: hex16(3), bytes: "0505", mime: "image/webp" }]);
        const second = find<HTMLImageElement>("picture-preview")!.getAttribute("src");
        expect(second).toMatch(/\.image\/webp\.2$/);
        expect(find<HTMLImageElement>("group-picture", row(3)!)!.dataset.hash).toBe(pictureHash("0505"));
        // Taken away: the generated one again, here and in the list.
        await press(find("picture-remove"));
        expect(plugin.made("remove_group_picture")).toEqual([{ conv: hex16(3) }]);
        expect(find("picture-preview")).toBeNull();
        expect(text(find("group-letter", find("picture-chooser")!))).toBe("G");
        expect(find("group-picture", row(3)!)).toBeNull();
        expect(text(find("picture-choose"))).toBe("Choose picture");
        // What the plugin refuses is said.
        plugin.conv(hex16(3)).members = ["bob", "carol"];
        await choosePicture(new File([new Uint8Array([6])], "late.png", { type: "image/png" }));
        expect(text(find("info-error"))).toBe("you are not a member of this group any more");
        // The thread says who did what.
        await press(find("info-back"));
        expect(all("system-line").map((l) => text(l).replace(/ \d\d:\d\d$/, ""))).toEqual(["@bob changed the group’s picture", "You changed the group’s picture", "You removed the group’s picture"]);
    });

    it("shows a group one has left its picture and no way to change it", async () => {
        const plugin = alice().group(3, "Garden", ["bob", "carol"], "bob", { left: true, picture: { hash: pictureHash("aa"), mime: "image/webp", bytes: "aa" } });
        await show(plugin, `/c/${hex16(3)}/info`);
        expect(find("group-picture", find("info")!)).toBeTruthy();
        expect(find("picture-pick")).toBeNull();
        expect(find("picture-input")).toBeNull();
    });

    it("lets the admin add, remove and rename", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}`);
        await press(find("open-info"));
        expect(members()).toEqual(["alice", "bob", "carol"]);
        expect(all("member-remove")).toHaveLength(2);
        expect(find("member-remove", document.querySelector('[data-member="alice"]')!)).toBeNull();
        await press(find("member-remove", document.querySelector('[data-member="carol"]')!));
        expect(plugin.made("remove_members")).toEqual([{ conv: hex16(3), members: ["carol"] }]);
        expect(members()).toEqual(["alice", "bob"]);
        // Add: the people who are not members.
        await press(find("members-add"));
        // Who is in already is shown as that, and cannot be pressed.
        expect(all("person").map((p) => [p.dataset.person, p.dataset.state, p.getAttribute("aria-disabled")])).toEqual([["bob", "in", "true"], ["carol", "ready", null], ["dave", "no-key", "true"]]);
        expect(text(person("bob"))).toBe("Bobby@bobAlready in this group");
        await press(person("carol"));
        await press(find("members-add-done"));
        expect(plugin.made("add_members")).toEqual([{ conv: hex16(3), members: ["carol"] }]);
        expect(members()).toEqual(["alice", "bob", "carol"]);
        // Rename.
        expect(find("group-rename")).toBeNull();
        await type(find<HTMLInputElement>("group-name"), "Allotment");
        await press(find("group-rename"));
        expect(plugin.made("rename_group")).toEqual([{ conv: hex16(3), name: "Allotment" }]);
        expect(text(row(3))).toContain("Allotment");
        // Back in the conversation: what was done is said there.
        await press(find("info-back"));
        expect(all("system-line").map((l) => text(l).replace(/ \d\d:\d\d$/, ""))).toEqual(["You removed @carol", "You added @carol", "You named the group “Allotment”"]);
    });

    it("shows somebody who is not the admin no way to remove a member, but lets them add and leave", async () => {
        const plugin = alice().contact("erin2").group(3, "Garden", ["bob", "alice", "carol"], "bob");
        plugin.say(3, "bob", "welcome", NOON - 1000);
        await show(plugin, `/c/${hex16(3)}/info`);
        expect(members()).toEqual(["bob", "alice", "carol"]);
        expect(all("member-remove")).toEqual([]);
        expect(text(document.querySelector('[data-member="bob"]'))).toBe("Bobby@bobAdmin");
        expect(find("members-add")).toBeTruthy();
        await press(find("group-leave"));
        expect(plugin.made("leave_group")).toEqual([]);
        await press(find("group-leave-sure"));
        expect(plugin.made("leave_group")).toEqual([{ conv: hex16(3) }]);
        // Out: the list, without it.
        expect(find("info")).toBeNull();
        expect(rowsOf()).toEqual([]);
    });

    it("says the plugin's own words when it refuses", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}/info`);
        plugin.convs[2].admin = "bob";
        await press(all("member-remove")[0]);
        expect(text(find("info-error"))).toBe("Only the group's admin can remove a member.");
    });
});

// ------------------------------------------------------------------- calls

describe("a call", () => {
    const CALL = hex16(0xc1);
    const bobLeg = (more: Partial<CallLine["peers"][number]> = {}) => ({ account: "bob", device: hex16(0xd1), leg: "l1", state: "connecting" as const, verified: false, audio: true, video: true, ...more });
    const ring = (more: Partial<CallLine> = {}): CallLine => ({
        call: CALL,
        conv: hex16(1),
        group: false,
        from: "bob",
        outgoing: false,
        video: true,
        state: "ringing-in",
        reason: "",
        verified: false,
        at_ms: NOON,
        active_ms: 0,
        audio: true,
        camera: true,
        peers: [bobLeg({ state: "ringing" })],
        ...more,
    });
    const tell = (plugin: FakePlugin, more: Partial<CallLine> = {}) => say(() => plugin.emit("call", { info: ring(more) }));
    const stream = () => new MediaStream();

    it("is started by the buttons of the conversation, through the carriers' module, and is its own screen with the controls named", async () => {
        const plugin = talking();
        const { pressed } = await show(plugin, `/c/${hex16(1)}`);
        await press(find("call-audio"));
        expect(pressed).toContain("start audio");
        expect(plugin.made("call_start")).toEqual([{ conv: hex16(1), video: false }]);
        const screen = find("call")!;
        expect(screen.dataset.state).toBe("ringing-out");
        expect(text(find("call-said"))).toBe("Calling…");
        expect(accountsIn(find("call")!.querySelector(".call-title"))).toEqual(["bob"]);
        expect(Array.from(screen.querySelectorAll(".call-word"), (w) => w.textContent)).toEqual(["Mute", "Camera on", "Cancel"]);
        // (One call at a time: the buttons wait.)
        expect(find<HTMLButtonElement>("call-video")!.disabled).toBe(true);
        // It is drawn over the conversation's pane, and nowhere in a bar of the dock's.
        expect(screen.parentElement!.className).toBe("call-over");
    });

    it("says the plugin's words when a call cannot be started, and goes on when typing cannot be told", async () => {
        const plugin = talking();
        plugin.built = false;
        await show(plugin, `/c/${hex16(1)}`);
        await press(find("call-video"));
        expect(text(find("conversation-error"))).toBe("The call could not be started: not built yet");
        expect(find("call")).toBeNull();
        await type(composer(), "still works");
        await press(find("send"));
        expect(plugin.made("send_text").map((s) => s.text)).toEqual(["still works"]);
        expect(find("composer-error")).toBeNull();
    });

    it.each([
        ["blocked", true, "Chat may not use the microphone and the camera here", "No app may use them until you allow it. In Settings, turn Chat on under “May use the camera and microphone”. Then load this page again and call"],
        ["denied", false, "The browser did not let Chat use the microphone", "site settings"],
        ["none", false, "No microphone was found", "Connect one"],
        ["in-use", true, "Chat could not read the microphone and the camera", "Another app may be using it"],
        ["unsupported", true, "This browser cannot make calls here", "WebRTC"],
        ["no-relay", false, "This call cannot connect", "Relay only is on in Settings and there is no relay server: this call cannot connect."],
    ] as const)("where the microphone or the camera cannot be had (%s) says so on a typed screen, with how to allow it, and starts no call", async (kind, video, title, how) => {
        const plugin = talking();
        const { refuses, pressed } = await show(plugin, `/c/${hex16(1)}`);
        refuses.kind = kind;
        await press(find(video ? "call-video" : "call-audio"));
        const screen = find("media-refused")!;
        expect(screen.dataset.kind).toBe(kind);
        expect(text(screen.querySelector("h2"))).toBe(title);
        expect(text(screen)).toContain(how);
        expect(text(screen)).toContain("No call was started, and nothing was sent.");
        // NO HALF-STARTED CALL: the plugin was told nothing, and no call is drawn.
        expect(plugin.made("call_start")).toEqual([]);
        expect(pressed).toEqual([]);
        expect(find("call")).toBeNull();
        expect(find("conversation-error")).toBeNull();
        await press(find("media-refused-ok"));
        expect(find("media-refused")).toBeNull();
    });

    it("blocked by the account's settings: the screen offers the dock's Settings, and asks the dock for them only at the press", async () => {
        dockSaid.settings = 0;
        const plugin = talking();
        const { refuses } = await show(plugin, `/c/${hex16(1)}`);
        refuses.kind = "blocked";
        await press(find("call-audio"));
        expect(text(find("media-refused-settings"))).toBe("Open Settings");
        expect(text(find("media-refused-ok"))).toBe("Not now");
        expect(dockSaid.settings).toBe(0);
        await press(find("media-refused-settings"));
        expect(dockSaid.settings).toBe(1);
        expect(find("media-refused")).toBeNull();
        expect(plugin.made("call_start")).toEqual([]);
        // Refused by the browser: the dock's Settings are no help, and are not offered.
        refuses.kind = "denied";
        await press(find("call-audio"));
        expect(find("media-refused-settings")).toBeNull();
        expect(text(find("media-refused-ok"))).toBe("OK");
    });

    it("not reached while closed is said at the top of the list and in Settings, with the way to the dock's Settings; allowed, or on a page of its own, nothing is said", async () => {
        dockSaid.settings = 0;
        dockSaid.reached = false;
        dockSaid.rings = false;
        try {
            await show(talking());
            const notice = find("reach-notice")!;
            expect(text(notice.querySelector("h2"))).toBe("Chat does not ring while it is closed");
            expect(text(notice)).toContain("a call does not ring, nothing here tells you that somebody is writing to you");
            expect(text(notice)).toContain("turn it on in Settings under “May ring you”. For messages only, turn it on under “May reach you when closed”.");
            await press(find("reach-settings"));
            expect(dockSaid.settings).toBe(1);
            // "Not now" puts it away; Chat's own Settings still say it.
            await press(find("reach-later"));
            expect(find("reach-notice")).toBeNull();
            await act(async () => void router.navigate("/settings"));
            await settle();
            expect(find("settings-reach")!.dataset.reached).toBe("0");
            expect(text(find("settings-reach"))).toContain("Chat does not ring while it is closed");
            await press(find("settings-reach-open"));
            expect(dockSaid.settings).toBe(2);
        } finally {
            dockSaid.reached = true;
            dockSaid.rings = true;
        }
    });

    it("rung and reached while closed, or with no dock: no notice; reached but not rung: the shorter words", async () => {
        await show(talking());
        expect(find("reach-notice")).toBeNull();
        await act(async () => root.unmount());
        // Reached while closed but not rung: said in the shorter words.
        dockSaid.rings = false;
        try {
            await show(talking());
            expect(find("reach-notice")!.dataset.reached).toBe("1");
            expect(text(find("reach-notice"))).toContain("Messages reach you while Chat is closed, but a call does not ring.");
            await act(async () => root.unmount());
            dockSaid.reached = false;
            await show(talking(), "/", { noDock: true });
            expect(find("reach-notice")).toBeNull();
        } finally {
            dockSaid.reached = true;
            dockSaid.rings = true;
        }
    });

    it("a call that rings stays ringing when the microphone is refused at Accept", async () => {
        const plugin = talking();
        const { refuses, pressed } = await show(plugin);
        await tell(plugin);
        refuses.kind = "denied";
        await press(find("call-accept"));
        expect(find("media-refused")!.dataset.kind).toBe("denied");
        expect(find("call-incoming")).toBeTruthy();
        expect(pressed).toEqual([]);
    });

    it("rings as a sheet with who calls, Accept, Audio only and Decline; then the call's screen with Mute, Camera and End, pressed on the module", async () => {
        const plugin = talking();
        const { pressed } = await show(plugin);
        await tell(plugin);
        const sheet = find("call-incoming")!;
        expect(sheet.getAttribute("role")).toBe("alertdialog");
        expect(text(sheet)).toContain("Incoming video call");
        expect(accountsIn(sheet)).toEqual(["bob"]);
        expect(Array.from(sheet.querySelectorAll(".call-word"), (w) => w.textContent)).toEqual(["Decline", "Audio only", "Accept"]);
        expect(find("call")).toBeNull();
        await press(find("call-accept"));
        expect(pressed).toContain(`accept ${CALL} video`);
        await tell(plugin, { state: "connecting", peers: [bobLeg()] });
        expect(find("call-incoming")).toBeNull();
        expect(text(find("call-said"))).toBe("Connecting…");
        await tell(plugin, { state: "active", active_ms: NOON - 192_000, verified: true, peers: [bobLeg({ state: "active", verified: true })] });
        expect(all("call")).toHaveLength(1);
        expect(text(find("call-said"))).toBe("3:12");
        await press(find("call-mute"));
        expect(pressed).toContain("muted true");
        expect(find("call-mute")!.getAttribute("aria-label")).toBe("Unmute");
        expect(find("call-mute")!.getAttribute("aria-pressed")).toBe("true");
        await press(find("call-camera"));
        expect(pressed).toContain("camera true");
        expect(find("call-camera")!.getAttribute("aria-label")).toBe("Camera off");
        await press(find("call-end"));
        expect(pressed).toContain(`hangup ${CALL}`);
        await tell(plugin, { state: "ended", reason: "" });
        expect(find("call")).toBeNull();
        expect(text(find("call-ended"))).toBe("Call ended");
        await press(labelled("Dismiss", find("call-ended")!));
        expect(find("call-ended")).toBeNull();
    });

    it("accepts a video call with the microphone only, and declines", async () => {
        const plugin = talking();
        const { pressed } = await show(plugin);
        await tell(plugin);
        await press(find("call-accept-audio"));
        expect(pressed).toContain(`accept ${CALL} audio`);
        await tell(plugin, { video: false });
        expect(text(find("call-incoming"))).toContain("Incoming call");
        expect(find("call-accept-audio")).toBeNull();
        await press(find("call-decline"));
        expect(pressed).toContain(`decline ${CALL}`);
    });

    it.each([
        ["answered-elsewhere", "Answered on another device"],
        ["declined-elsewhere", "Declined on another device"],
        ["missed", "Missed call from @bob"],
        ["declined", "Declined"],
        ["busy", "Busy: they are in another call"],
        ["no-answer", "No answer"],
        ["cancelled", "Call cancelled"],
        ["unverified", "Call ended: the connection was not between the keys the accounts signed. Nothing was sent or played."],
    ])("says how a call ended (%s)", async (reason, said) => {
        const plugin = talking();
        await show(plugin);
        await tell(plugin);
        await tell(plugin, { state: "ended", reason });
        expect(find("call-incoming")).toBeNull();
        expect(find("call-ended")!.dataset.reason).toBe(reason);
        expect(text(find("call-ended"))).toBe(said);
    });

    it("says verified only from the plugin's flag, and direct or relayed only from the module", async () => {
        const plugin = talking();
        const { setMedia } = await show(plugin);
        await tell(plugin, { state: "active", active_ms: NOON });
        expect(find("call-verified")).toBeNull();
        expect(find("call-route")).toBeNull();
        // The module knowing the route says nothing about who is at the other end.
        await say(() => setMedia(CALL, { route: "direct" }));
        expect(text(find("call-route"))).toBe("Direct");
        expect(find("call-verified")).toBeNull();
        await tell(plugin, { state: "active", active_ms: NOON, verified: true });
        expect(text(find("call-verified"))).toBe("verified");
        await say(() => setMedia(CALL, { route: "relayed" }));
        expect(text(find("call-route"))).toBe("Via a relay");
        await say(() => setMedia(CALL, { relayFrom: "host" }));
        expect(text(find("call-route"))).toBe("Via your host's relay");
        await say(() => setMedia(CALL, { relayFrom: "own" }));
        expect(text(find("call-route"))).toBe("Via your own relay server");
        // No relay at all is said in plain words only where the module says the host failed and there is none.
        expect(find("call-no-relay")).toBeNull();
        await say(() => setMedia(CALL, { relay: "host-unreachable" }));
        expect(text(find("call-no-relay"))).toBe("No relay available: this call works only where the two devices can reach each other directly, such as on the same network.");
        expect(find("call-allowance-used")).toBeNull();
        await say(() => setMedia(CALL, { relay: null, allowanceUsed: true }));
        expect(find("call-no-relay")).toBeNull();
        expect(text(find("call-allowance-used"))).toBe("This month's transfer at your host is used: the call goes on without its relay.");
        await tell(plugin, { state: "active", active_ms: NOON, verified: false });
        expect(find("call-verified")).toBeNull();
    });

    it("shows a picture only of a verified connection that sends one, plays the sound apart from the screen, and this device's camera small", async () => {
        const plugin = talking();
        const { setMedia } = await show(plugin);
        const theirs = stream();
        await tell(plugin, { state: "connecting", peers: [bobLeg()] });
        expect(find("call-tile")!.dataset.picture).toBe("0");
        expect(find("call-remote")).toBeNull();
        expect(find("call-sound")).toBeNull();
        expect(find("call-self")).toBeNull();
        // (The module hands a stream over only for a verified connection: the screen draws what it is handed.)
        await say(() => setMedia(CALL, { remote: [{ leg: "l1", account: "bob", stream: theirs }], self: stream(), camera: true }));
        await tell(plugin, { state: "active", active_ms: NOON, verified: true, peers: [bobLeg({ state: "active", verified: true })] });
        expect(find("call-tile")!.dataset.picture).toBe("1");
        expect((find("call-remote") as HTMLVideoElement).srcObject).toBe(theirs);
        expect((find("call-remote") as HTMLVideoElement).muted).toBe(true);
        expect(find("call-sound")!.tagName).toBe("AUDIO");
        expect((find("call-sound") as HTMLAudioElement).srcObject).toBe(theirs);
        expect(find("call-self")).toBeTruthy();
        // Their camera off: the face again, the sound still.
        await tell(plugin, { state: "active", active_ms: NOON, verified: true, peers: [bobLeg({ state: "active", verified: true, video: false, audio: false })] });
        expect(find("call-tile")!.dataset.picture).toBe("0");
        expect(labelled("muted", find("call-tile")!)).toBeTruthy();
        expect(find("call-sound")).toBeTruthy();
    });

    it("offers to flip the camera only with more than one, and where the sound goes only where the browser lets a page choose", async () => {
        const plugin = talking();
        const { setMedia, pressed } = await show(plugin);
        await tell(plugin, { state: "active", active_ms: NOON, verified: true, peers: [bobLeg({ state: "active", verified: true })] });
        expect(find("call-flip")).toBeNull();
        expect(find("call-output")).toBeNull();
        expect(text(find("call-no-output"))).toContain("This browser does not let a page choose between speaker and earpiece");
        await say(() => setMedia(CALL, { camera: true, cameras: 1 }));
        expect(find("call-flip")).toBeNull();
        await say(() => setMedia(CALL, { cameras: 2, outputs: [{ id: "a", label: "Speaker" }, { id: "b", label: "Headset" }], output: "a" }));
        expect(find("call-no-output")).toBeNull();
        await press(find("call-flip"));
        expect(pressed).toContain("flip");
        expect(find("call-output")!.getAttribute("aria-label")).toBe("Speaker");
        await press(find("call-output"));
        expect(pressed).toContain("output b");
        expect(find("call-output")!.getAttribute("aria-label")).toBe("Headset");
    });

    it("becomes a bar that leads back when another conversation is looked at, and the sound goes on", async () => {
        const plugin = talking();
        const { setMedia, pressed } = await show(plugin, `/c/${hex16(1)}`);
        await say(() => setMedia(CALL, { remote: [{ leg: "l1", account: "bob", stream: stream() }] }));
        await tell(plugin, { state: "active", active_ms: NOON - 7000, verified: true, peers: [bobLeg({ state: "active", verified: true })] });
        expect(find("call")).toBeTruthy();
        expect(find("call-mini")).toBeNull();
        const sound = find("call-sound");
        await say(() => router.navigate(`/c/${hex16(2)}`));
        expect(find("call")).toBeNull();
        const bar = find("call-mini")!;
        expect(text(bar)).toContain("@bob");
        expect(text(find("call-said"))).toBe("0:07");
        expect(find("call-verified")).toBeTruthy();
        // (The same element plays: it was not made again.)
        expect(find("call-sound")).toBe(sound);
        await press(find("call-mute"));
        expect(pressed).toContain("muted true");
        await press(find("call-show"));
        expect(find("call")).toBeTruthy();
        expect(find("call-mini")).toBeNull();
        await press(find("call-hide"));
        expect(find("call-mini")).toBeTruthy();
        await press(find("call-end"));
        expect(pressed).toContain(`hangup ${CALL}`);
    });

    it("draws everybody of a group call, says a group is too large for one, and offers to join one that is on", async () => {
        const plugin = talking().group(4, "Choir", ["alice", "bob", "carol", "dave", "erin"]);
        const { pressed } = await show(plugin, `/c/${hex16(4)}`);
        await press(find("call-audio"));
        expect(text(find("conversation-error"))).toBe("Group calls are limited to 4 people, and this group has 5.");
        expect(pressed).toEqual([]);
        plugin.callOn.add(hex16(3));
        await say(() => router.navigate(`/c/${hex16(3)}`));
        expect(text(find("call-on"))).toContain("A call is on in this group.");
        await press(find("call-join"));
        expect(plugin.made("call_start")).toEqual([{ conv: hex16(3), video: false }]);
        const two = [bobLeg({ state: "active", verified: true }), { ...bobLeg(), account: "carol", leg: "l2" }];
        await say(() => plugin.emit("call", { info: ring({ call: plugin.made("call_start").length ? hex16(0xca12) : CALL, conv: hex16(3), group: true, outgoing: true, from: "alice", state: "active", active_ms: NOON, peers: two }) }));
        expect(all("call-tile").map((t) => t.dataset.account)).toEqual(["bob", "carol"]);
        expect(find("call")!.dataset.parties).toBe("3");
        expect(text(find("call")!.querySelector(".call-title b"))).toBe("Garden");
        expect(Array.from(find("call")!.querySelectorAll(".call-word"), (w) => w.textContent).at(-1)).toBe("Leave");
        expect(find("call-on")).toBeNull();
    });

    it("a group's call that was left and joined again inside the few seconds its ended line shows stays on the screen", async () => {
        vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"], now: NOON, shouldAdvanceTime: true });
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}`);
        const group = { conv: hex16(3), group: true, outgoing: true, from: "alice" };
        await tell(plugin, { ...group, state: "active", active_ms: NOON });
        await tell(plugin, { ...group, state: "ended" });
        expect(find("call-ended")).toBeTruthy();
        // Joined again: the same call.
        await tell(plugin, { ...group, state: "active", active_ms: NOON });
        expect(find("call")).toBeTruthy();
        await act(async () => void vi.advanceTimersByTime(7000));
        await settle();
        expect(find("call")).toBeTruthy();
        expect(find("call-ended")).toBeNull();
    });

    it("writes a call's line in the conversation: how long, missed, declined, no answer", async () => {
        const plugin = talking();
        plugin.say(1, "alice", "video 192", NOON - 900, { kind: "call", note: "answered" });
        plugin.say(1, "bob", "voice 45", NOON - 800, { kind: "call", note: "answered" });
        plugin.say(1, "bob", "voice 0", NOON - 700, { kind: "call", note: "missed" });
        plugin.say(1, "bob", "voice 0", NOON - 600, { kind: "call", note: "declined" });
        plugin.say(1, "alice", "video 0", NOON - 500, { kind: "call", note: "no-answer" });
        plugin.say(1, "alice", "voice 0", NOON - 400, { kind: "call", note: "cancelled" });
        plugin.say(1, "alice", "voice 0", NOON - 300, { kind: "call", note: "busy" });
        await show(plugin, `/c/${hex16(1)}`);
        expect(all("call-line").map((l) => [l.dataset.outcome, text(l)])).toEqual([
            ["answered", "Video call, 3 min 12 s"],
            ["answered", "Call, 45 s"],
            ["missed", "Missed call"],
            ["declined", "Declined call"],
            ["no-answer", "No answer to your video call"],
            ["cancelled", "Cancelled call"],
            ["busy", "Busy: your call was not taken"],
        ]);
        // (Each with its time.)
        expect(all("call-line").every((l) => /\d\d:\d\d$/.test(text(l.closest("[data-testid=system-line]"))))).toBe(true);
    });
});

// ------------------------------------------------------------- the layout

describe("the layout", () => {
    it("on a wide frame has the list beside what is open, and the ways to a new message and group at the list's top", async () => {
        await show(talking(), `/c/${hex16(1)}`);
        expect(find("shell")!.dataset.narrow).toBe("0");
        expect(find("pane-list")).toBeTruthy();
        expect(find("pane-main")).toBeTruthy();
        expect(find("tabs")).toBeNull();
        expect(find("back")).toBeNull();
        expect(row(1)!.getAttribute("aria-current")).toBe("page");
        await press(find("nav-new"));
        expect(find("new-message")).toBeTruthy();
        expect(find("pane-list")).toBeTruthy();
        await press(find("nav-new-group"));
        expect(find("new-group")).toBeTruthy();
    });

    it("on a phone shows one pane at a time, with the navigation at the bottom and a way back in the conversation", async () => {
        narrow = true;
        await show(talking());
        expect(find("shell")!.dataset.narrow).toBe("1");
        expect(find("pane-list")).toBeTruthy();
        expect(find("pane-main")).toBeNull();
        expect(text(find("tabs"))).toBe("Chats (4)New messageNew group");
        await press(row(1));
        expect(find("pane-list")).toBeNull();
        expect(find("conversation")).toBeTruthy();
        // The composer has the bottom there, not the bar.
        expect(find("tabs")).toBeNull();
        await press(find("back"));
        expect(find("pane-list")).toBeTruthy();
        expect(find("conversation")).toBeNull();
        await press(find("nav-new", find("tabs")!));
        expect(find("new-message")).toBeTruthy();
        expect(find("pane-list")).toBeNull();
        expect(find("tabs")).toBeTruthy();
    });

    it("draws no bar of its own in the dock, and one line on a page of its own", async () => {
        await show(talking());
        expect(find("own-header")).toBeNull();
        await act(async () => root.unmount());
        await show(talking(), "/", { ownTab: true });
        expect(accountsIn(find("own-header"))).toEqual(["alice"]);
    });

    it("shows every account's name through the one component", async () => {
        const plugin = talking();
        plugin.dm(4, "erin", { title: "erin" });
        plugin.say(4, "erin", "hi", NOON - 100);
        await show(plugin, `/c/${hex16(3)}/info`);
        // Each name in the account's style is the component's: the mark, the name, and what it is said of.
        const drawn = Array.from(document.querySelectorAll<HTMLElement>("[data-account]"));
        expect(drawn.map((el) => el.dataset.account).sort()).toEqual(["alice", "bob", "carol", "carol", "erin"]);
        for (const el of drawn) {
            expect(el.textContent).toBe(`@${el.dataset.account}`);
            expect(el.classList.contains("account")).toBe(true);
        }
        // A conversation whose title is the account itself is drawn as the account; a nickname is ordinary words.
        expect(accountsIn(row(4)!.querySelector(".row-title"))).toEqual(["erin"]);
        expect(accountsIn(row(1)!.querySelector(".row-title"))).toEqual([]);
        expect(text(row(1)!.querySelector(".row-title"))).toBe("Bobby");
        // Nowhere is a name of the network's accounts drawn bare with the mark.
        for (const el of drawn) el.remove();
        expect(text()).not.toMatch(/@(alice|bob|carol|erin)\b/);
    });
});

// ------------------------------------------------- the account's keys

/** What the page asked the plugin about keys: only ever `open`. */
const KEY_METHODS = ["open", "unlock", "publish_keys", "make_seed_needed", "settings_read", "settings_write"];
const keyCalls = (plugin: FakePlugin) => plugin.calls.map((c) => c.method as string).filter((m) => KEY_METHODS.includes(m));

/** Chat is open: no screen stands in front, and the list's page is drawn. */
const open = () => document.querySelector('[data-testid^="gate-"]') === null && document.querySelector(".gate") === null && text() !== "";

describe("the account's keys", () => {
    it("THE FIRST RUN ASKS NOTHING ABOUT KEYS: Chat opens, with one call and no screen in between", async () => {
        const plugin = new FakePlugin("alice").ready().contact("bob");
        await show(plugin);
        expect(document.querySelector('[data-testid^="gate-"]')).toBeNull();
        expect(open()).toBe(true);
        // (Once, and once more when the plugin says its status changed: the second finds Chat open and asks nobody.)
        expect(keyCalls(plugin)).toEqual(["open", "open"]);
        // Nothing of a key is anywhere on the page or kept by it.
        expect(text()).not.toMatch(/seed|publish|your chat key|unlock/i);
        expect(JSON.stringify({ ...localStorage })).not.toMatch(/seed|key/i);
    });

    it("an account whose key roots are not on the network yet is told to wait, and Chat opens by itself when they are", async () => {
        const plugin = new FakePlugin("alice").contact("bob");
        await show(plugin);
        expect(text(find("gate-pending"))).toContain("Getting your account ready");
        // Nothing to press: no button is offered.
        expect(find("gate-pending")!.querySelectorAll("button")).toHaveLength(0);
        plugin.ready();
        await wait(PENDING_MS + 200);
        await settle();
        expect(find("gate-pending")).toBeNull();
        expect(open()).toBe(true);
        expect(keyCalls(plugin).every((m) => m === "open")).toBe(true);
    });

    it("says so when the vault is locked, and goes on when it is unlocked", async () => {
        const plugin = new FakePlugin("alice").contact("bob").keysBecome("locked");
        await show(plugin);
        expect(text(find("gate-locked"))).toContain("Unlock your vault to read your messages");
        expect(text(find("gate-locked"))).toContain("@alice");
        expect(open()).toBe(false);
        plugin.ready();
        await press(button("Try again"));
        expect(find("gate-locked")).toBeNull();
        expect(open()).toBe(true);
    });

    it("a vault that locks while Chat is open closes it: the screen says so, and what was shown is gone", async () => {
        const plugin = talking();
        await show(plugin);
        expect(rowsOf().length).toBeGreaterThan(0);
        await say(() => plugin.keysBecome("locked"));
        expect(find("gate-locked")).toBeTruthy();
        expect(rowsOf()).toEqual([]);
        plugin.ready();
        await press(button("Try again"));
        expect(rowsOf().length).toBeGreaterThan(0);
    });

    it("says so when this device signed in with another passkey than the account's: nothing is offered that would change the account", async () => {
        const plugin = new FakePlugin("alice").contact("bob").keysBecome("other-passkey");
        await show(plugin);
        const screen = find("gate-other-passkey")!;
        expect(text(screen)).toContain("This device used a different passkey");
        expect(text(screen)).toContain("Nothing is changed on the network from here");
        // One button, and it only asks again.
        expect(Array.from(screen.querySelectorAll("button")).map((b) => text(b))).toEqual(["Try again"]);
        await press(button("Try again"));
        expect(find("gate-other-passkey")).toBeTruthy();
        expect(keyCalls(plugin)).toEqual(["open", "open"]);
    });

    it("says so when the browser keeps the vault apart from this page, and where to open Chat instead on a page of its own", async () => {
        const plugin = new FakePlugin("alice").contact("bob").keysBecome("apart");
        await show(plugin, "/", { ownTab: true });
        expect(text(find("gate-apart"))).toContain("This browser keeps your vault apart from this page");
        expect(text(find("gate-apart"))).toContain("Open Chat from the network's home page");
        await act(async () => root.unmount());
        await show(plugin);
        expect(text(find("gate-apart"))).not.toContain("Open Chat from the network's home page");
    });

    it("says what went wrong when the plugin refuses, with the way to try again", async () => {
        const plugin = new FakePlugin("alice").ready().contact("bob");
        const call = plugin.call.bind(plugin);
        let fail = true;
        plugin.call = ((method: string, args: never) => (method === "open" && fail ? Promise.reject(new Error("the node did not answer")) : call(method as "status", args))) as typeof plugin.call;
        await show(plugin);
        expect(text(find("gate-error"))).toContain("the node did not answer");
        fail = false;
        await press(button("Try again"));
        expect(open()).toBe(true);
    });

    it("asks to sign in when nobody is, with the way there only on a page of its own", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        expect(text(find("gate-signed-out"))).toContain("Sign in to use Chat");
        expect(button("Sign in")).toBeUndefined();
        expect(plugin.calls).toEqual([]);
        await act(async () => root.unmount());
        const { signIn } = await show(plugin, "/", { ownTab: true });
        await press(button("Sign in"));
        expect(signIn).toHaveBeenCalledTimes(1);
    });

    it("waits while the plugin is starting", async () => {
        const plugin = new FakePlugin("alice", "starting");
        await show(plugin);
        expect(find("gate-starting")).toBeTruthy();
        expect(plugin.calls).toEqual([]);
    });

    it("an account whose Chat is not open on this device is told who knocked, and nothing else", async () => {
        const plugin = new FakePlugin("alice").keysBecome("locked");
        plugin.knocked = ["bob"];
        await show(plugin);
        const told = document.querySelector(".knocks");
        expect(text(told)).toContain("bob wants to write to you");
        expect(told?.getAttribute("data-knocks")).toBe("bob");
        expect(find("gate-locked")).toBeTruthy();
    });
});

// ------------------------------------------------------------------ the fields (components/fields.tsx)

/** The words of a field that a password manager reads. */
const wordsOf = (field: Element) => ["name", "id", "placeholder", "aria-label", "title", "autocomplete"].map((attr) => field.getAttribute(attr) ?? "");
/** EVERY field that takes text on the page as it is now is one of the shared ones, and says so to a browser's password manager. */
const quietFields = () => {
    const fields = Array.from(document.querySelectorAll<HTMLElement>('input:not([type="file"]), textarea, [contenteditable]'));
    for (const field of fields) {
        const what = `${field.tagName} ${field.dataset.testid}`;
        expect(field.dataset.field, what).toMatch(/^(search|line|message)$/);
        expect(field.getAttribute("autocomplete"), what).toBe("off");
        expect([field.getAttribute("data-1p-ignore"), field.getAttribute("data-lpignore"), field.getAttribute("data-bwignore"), field.getAttribute("data-form-type")], what).toEqual(["true", "true", "true", "other"]);
        expect(field.hasAttribute("name") || field.hasAttribute("id"), what).toBe(false);
        for (const words of wordsOf(field).slice(0, 5)) expect(words, what).not.toMatch(WORDS_A_MANAGER_READS);
        expect(field.closest("form"), what).toBeNull();
        expect(field.getAttribute("type") ?? "", what).not.toMatch(/^(password|email|tel)$/);
    }
    return fields.map((field) => `${field.dataset.field}:${field.dataset.testid}`);
};

describe("every field that takes text", () => {
    it("is made in components/fields.tsx and nowhere else, and no page has a form", () => {
        const src = path.resolve(__dirname);
        const files = (dir: string): string[] => fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? files(path.join(dir, entry.name)) : /\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name) && entry.name !== "fields.tsx" ? [path.join(dir, entry.name)] : []));
        const found: string[] = [];
        for (const file of files(src)) {
            const text = fs.readFileSync(file, "utf8");
            // (A tag in the code, not the word in a comment: a tag is followed by a space, a line's end or its close.)
            for (const made of text.matchAll(/<(input|textarea|form|select)(?=[\s/>])[^>]*/g)) {
                const hiddenFile = made[1] === "input" && /type="file"/.test(made[0]) && /\bhidden\b/.test(made[0]);
                if (!hiddenFile && !/^\s*(\/\/|\*)/.test(text.slice(text.lastIndexOf("\n", made.index) + 1, made.index))) found.push(`${path.relative(src, file)}: <${made[1]}`);
            }
            expect(text, file).not.toMatch(/contentEditable/);
        }
        expect(found).toEqual([]);
        // And the shared ones themselves: three, each with what tells a manager it is nobody's sign-in.
        const fields = fs.readFileSync(path.join(src, "components/fields.tsx"), "utf8");
        expect(Array.from(fields.matchAll(/^\s*(?:return )?<(input|textarea)\b/gm), (m) => m[1])).toEqual(["input", "input", "textarea"]);
        expect(fields.match(/\{\.\.\.QUIET\}/g)).toHaveLength(3);
    });

    it("says nothing a password manager reads as a sign-in's, on every screen that has one", async () => {
        const plugin = talking();
        // A new message: the search.
        await show(plugin, "/new");
        expect(quietFields()).toEqual(["search:people-filter"]);
        const search = find<HTMLInputElement>("people-filter")!;
        expect([search.type, search.getAttribute("role"), search.getAttribute("autocorrect"), search.getAttribute("autocapitalize"), search.getAttribute("spellcheck"), search.getAttribute("enterkeyhint")]).toEqual(["search", "combobox", "off", "none", "false", "search"]);
        expect([search.placeholder, search.getAttribute("aria-label")]).toEqual(["Search people", "Search people"]);
        // What a person needs told at length is beside the field, not in it.
        expect(text(find("people-hint"))).toBe("Type a nickname from your contacts, or somebody’s exact @account.");
        // A new group: the title, and with "+" the search.
        await act(async () => void router.navigate("/new-group"));
        await settle();
        await press(find("group-add"));
        expect(quietFields()).toEqual(["line:group-name", "search:people-filter"]);
        expect([find<HTMLInputElement>("group-name")!.type, find<HTMLInputElement>("group-name")!.placeholder]).toEqual(["text", "Group title"]);
        // A group's sheet with "Add people" open: the title and the search.
        await act(async () => void router.navigate(`/c/${hex16(3)}/info`));
        await settle();
        await press(find("members-add"));
        expect(quietFields()).toEqual(["line:group-name", "search:people-filter"]);
        // A conversation: the message.
        await act(async () => void router.navigate(`/c/${hex16(1)}`));
        await settle();
        expect(quietFields()).toEqual(["message:composer-text"]);
    });

    it("refuses, as it is made, words that would make a manager take it for a sign-in's field", () => {
        for (const words of ["Account name", "Username", "Your e-mail", "Login", "Name"]) expect(WORDS_A_MANAGER_READS.test(words), words).toBe(true);
        for (const words of ["Search people", "Group title", "Message"]) expect(WORDS_A_MANAGER_READS.test(words), words).toBe(false);
    });
});

describe("the search for people", () => {
    const person = (account: string) => document.querySelector<HTMLElement>(`[data-testid="person"][data-person="${account}"]`);
    it("is a combobox over its results: the arrows move, Enter presses, Escape empties", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}/info`);
        await press(find("members-add"));
        const search = find<HTMLInputElement>("people-filter")!;
        const list = find("people")!;
        expect([list.getAttribute("role"), search.getAttribute("aria-controls"), search.getAttribute("aria-expanded"), search.getAttribute("aria-activedescendant")]).toEqual(["listbox", list.id, "true", null]);
        expect(all("person").map((p) => p.getAttribute("role"))).toEqual(["option", "option", "option"]);
        // erin is no member, has a key and is found by her exact name: with dave (no key) and the members (in already), she alone can be pressed.
        await type(search, "erin");
        expect(all("person").map((p) => [p.dataset.person, p.getAttribute("aria-disabled")])).toEqual([["erin", null]]);
        await key(search, { key: "ArrowDown" });
        expect(search.getAttribute("aria-activedescendant")).toBe(person("erin")!.id);
        expect(person("erin")!.dataset.onKeys).toBe("1");
        await key(search, { key: "Enter" });
        // Chosen: a chip with its way out, and the one primary button counts.
        expect(all("person-chip").map((chip) => chip.dataset.person)).toEqual(["erin"]);
        expect(person("erin")!.getAttribute("aria-selected")).toBe("true");
        expect(find<HTMLButtonElement>("members-add-done")!.disabled).toBe(false);
        await key(search, { key: "Escape" });
        expect(search.value).toBe("");
        // The keys pass over what cannot be pressed (bob and carol are in already, dave has no key).
        await key(search, { key: "ArrowDown" });
        expect(search.getAttribute("aria-activedescendant")).toBeNull();
        // The chip's way out.
        await press(labelled("Take out @erin"));
        expect(find("people-chosen")).toBeNull();
        expect(find<HTMLButtonElement>("members-add-done")!.disabled).toBe(true);
        expect(plugin.made("add_members")).toEqual([]);
        await press(find("members-add-cancel"));
        expect(find("people-filter")).toBeNull();
        expect(find("members-add")).toBeTruthy();
    });
});

describe("leaving a group", () => {
    it("is a row apart from the rest, and asks once more before it is done", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}/info`);
        expect(text(find("group-count"))).toBe("3 members");
        expect(find("group-leave")!.closest(".leave")).toBeTruthy();
        expect(find("group-leave-ask")).toBeNull();
        await press(find("group-leave"));
        expect(find("group-leave-ask")!.getAttribute("role")).toBe("alertdialog");
        expect(text(find("group-leave-ask"))).toContain("Leave “Garden”?");
        await press(find("group-leave-stay"));
        expect(find("group-leave-ask")).toBeNull();
        expect(plugin.made("leave_group")).toEqual([]);
    });

    it("the title is edited in place: Enter or Save keeps it, Cancel puts it back", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(3)}/info`);
        await type(find<HTMLInputElement>("group-name"), "Orchard");
        await press(find("group-rename-cancel"));
        expect(find<HTMLInputElement>("group-name")!.value).toBe("Garden");
        await type(find<HTMLInputElement>("group-name"), "Orchard");
        await key(find("group-name"), { key: "Enter" });
        expect(plugin.made("rename_group")).toEqual([{ conv: hex16(3), name: "Orchard" }]);
        expect(find("group-rename")).toBeNull();
    });
});

describe("Chat's own settings", () => {
    const ON = "Messages kept on the chain are filled up to a few fixed sizes, so nobody can tell their length. Costs a little more fuel.";
    const OFF = "Messages kept on the chain take only the room they need. Their length can be seen; never what they say.";

    it("are reached from the top of the list, wide and narrow, and lead back", async () => {
        const plugin = talking();
        await show(plugin, "/");
        expect(find("nav-settings")!.getAttribute("aria-label")).toBe("Settings");
        await press(find("nav-settings"));
        expect(router.state.location.pathname).toBe("/settings");
        expect(text(find("settings")!.querySelector("h1"))).toBe("Settings");
        await press(find("settings-back"));
        expect(router.state.location.pathname).toBe("/");
        await act(async () => root.unmount());
        narrow = true;
        await show(plugin, "/");
        expect(find("pane-list")!.querySelector('[data-testid="nav-settings"]')).toBeTruthy();
        await press(find("nav-settings"));
        expect(find("settings")).toBeTruthy();
        expect(find("pane-list")).toBeNull();
    });

    it("the switch \"Hide message length\" is on until the person says otherwise, says what each choice does, and saves at the press", async () => {
        const plugin = talking();
        plugin.space = { granted: true, quota: 16 << 20, used: 0 };
        await show(plugin, "/settings");
        const toggle = find("hide-length")!;
        expect(toggle.getAttribute("role")).toBe("switch");
        expect(toggle.getAttribute("aria-checked")).toBe("true");
        expect(text(document.getElementById(toggle.getAttribute("aria-labelledby")!))).toBe("Hide message length");
        expect(toggle.getAttribute("aria-describedby")).toBe(find("hide-length-said")!.id);
        expect(text(find("hide-length-said"))).toBe(ON);
        expect(text(find("settings"))).toContain("Messages that go straight from your device to theirs are always filled up: that costs nothing.");
        await press(toggle);
        expect(plugin.made("set_settings")).toEqual([{ settings: { hide_length: false } }]);
        expect(find("hide-length")!.getAttribute("aria-checked")).toBe("false");
        expect(text(find("hide-length-said"))).toBe(OFF);
        // Kept in the account's Files: nothing more is said, and nothing is asked.
        expect(find("settings-note")).toBeNull();
        expect(find("files-room")).toBeNull();
        await press(find("hide-length"));
        expect(plugin.made("set_settings")[1]).toEqual({ settings: { hide_length: true } });
        expect(text(find("hide-length-said"))).toBe(ON);
        // Shown again, it is as it was left.
        await act(async () => root.unmount());
        plugin.settings = { hide_length: false };
        await show(plugin, "/settings");
        expect(find("hide-length")!.getAttribute("aria-checked")).toBe("false");
    });

    it("saving asks nothing: with no room in Files the screen says why, and one button asks Files", async () => {
        const plugin = talking();
        await show(plugin, "/settings");
        expect(find("settings-note")).toBeNull();
        await press(find("hide-length"));
        expect(plugin.made("files_room")).toEqual([]);
        expect(find("hide-length")!.getAttribute("aria-checked")).toBe("false");
        expect(find("settings-note")!.getAttribute("role")).toBe("status");
        expect(text(find("settings-note"))).toBe(NO_ROOM);
        // Files' question was put off, then answered with no: the plugin's sentence, never its kind.
        plugin.filesAnswer = "files-asked: Files is asking whether Chat may keep files for you. Answer there, then save your settings again.";
        await press(find("files-room"));
        expect(text(find("settings-error"))).toBe("Files is asking whether Chat may keep files for you. Answer there, then save your settings again.");
        expect(text(find("settings"))).not.toContain("files-asked");
        plugin.filesAnswer = "yes";
        await press(find("files-room"));
        expect(plugin.made("files_room").length).toBe(2);
        expect(find("settings-error")).toBeNull();
        expect(find("settings-note")).toBeNull();
        expect(find("files-room")).toBeNull();
    });

    it("where the room in Files is too small the way leads to Files", async () => {
        const plugin = talking();
        plugin.space = { granted: true, quota: 100, used: 90 };
        plugin.settingsNote = "This setting is kept on this device only for now. Chat needs 61 bytes more of your Files to keep your settings. Give it more space in Files, then try again.";
        await show(plugin, "/settings");
        expect(text(find("settings-note"))).toContain("Chat needs 61 bytes more of your Files");
        expect(find("files-room")).toBeNull();
        openedFiles.mockClear();
        await press(find("files-open"));
        expect(openedFiles).toHaveBeenCalledTimes(1);
    });
});
