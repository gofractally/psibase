// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at its API (test/fake-plugin.ts),
// a vault and a file in memory, and the carriers' module on made-up media
// (test/fake-rtc.ts: it passes the buttons to the plugin and writes down
// what was pressed): what each screen draws from the plugin's answers, what
// a press becomes as a call of the plugin, and that what a live query
// shows is drawn again when the plugin answers it again, with nothing
// asked a second time.
import fs from "node:fs";
import path from "node:path";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { createMemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { DRAFT_MS } from "@/components/composer";
import { WORDS_A_MANAGER_READS } from "@/components/fields";
import { REACTIONS } from "@/components/message";
import { LIST_PAGE, THREAD_MAX, THREAD_PAGE } from "@/hooks/use-chat";
import { type Vault, vaultSeedStore } from "@/identity";
import { ATTACHMENT_CAP } from "@/lib/attachments";
import type { CallLine, ConvInfo, Hex } from "@/plugin";
import type { ListName, ListPage, Live, Place, ThreadPage } from "@/reads";
import { DAY, FakePlugin, NOON, hex16, pictureHash, worded } from "@/test/fake-plugin";
import { type FakeRtc, fakeRtc } from "@/test/fake-rtc";
import { unanswered } from "@/test/unanswered";

import { hashedName, readableName } from "../../../Tokens/ui/e2e/names.mjs";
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

/** The vault: "sealing" puts one byte in front. Locked: it answers as the supervisor does (`code: "locked"`). */
class FakeVault implements Vault {
    locked = false;
    sealed = 0;
    opened = 0;
    private check() {
        if (this.locked) throw Object.assign(new Error("the vault is locked in this browser"), { code: "locked" });
    }
    async seal(_name: string, bytes: Uint8Array) {
        this.check();
        this.sealed++;
        return new Uint8Array([0x5e, ...bytes]);
    }
    async unseal(_name: string, sealed: Uint8Array) {
        this.check();
        this.opened++;
        return sealed.slice(1);
    }
}

/** What the plugin refused and nobody heard, since the test began. */
const left = unanswered();

let root: Root;
let router: Router;
let narrow = false;

const settle = async (rounds = 20) => {
    for (let i = 0; i < rounds; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const wait = (ms: number) => act(async () => { await new Promise((done) => setTimeout(done, ms)); });

type Shown = { vault: FakeVault; rtc: FakeRtc; pressed: string[]; routed: FakeRtc["routed"]; /** How often the way to Home's setting was pressed. */ settings: () => number };
/**
 * `setup: false`: the first screen of an account that has no chat key is left as it is (its one button is not pressed).
 * `settings: false`: the page is given no way to Home's setting.
 */
const show = async (plugin: FakePlugin, path = "/", more: { vault?: FakeVault; setup?: boolean; settings?: boolean } = {}): Promise<Shown> => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    router = createMemoryRouter(routes, { initialEntries: [path] });
    const vault = more.vault ?? new FakeVault();
    const rtc = fakeRtc(plugin);
    let settings = 0;
    const stores = new Map<string, ReturnType<typeof vaultSeedStore>>();
    const seeds = (user: string) => stores.get(user) ?? stores.set(user, vaultSeedStore(plugin, vault, user)).get(user)!;
    await act(async () => root.render(<App plugin={plugin} reads={plugin} rtc={rtc} router={router} seeds={seeds} onProceed={() => undefined} onMediaSettings={more.settings === false ? undefined : () => void settings++} />));
    await settle();
    if (more.setup !== false && find("gate-setup")) await press(button("Set up Chat"));
    return { vault, rtc, pressed: rtc.pressed, routed: rtc.routed, settings: () => settings };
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
const texts = () => bubbles().map((b) => text(b.querySelector(".text")));
/** The pages of threads the page asked for, in order: how many lines, below which number. */
const pagesOf = (plugin: FakePlugin) => plugin.asked.flatMap((a) => (a.query === "messages" ? [[a.last, a.before]] : []));
/** The calls of the plugin but the marking as read (which every line that comes to an open conversation makes). */
const commands = (plugin: FakePlugin) => plugin.calls.filter((call) => call.method !== "mark_read");

/** alice, with her keys, who knows bob ("Bobby"), carol and dave (who never opened Chat); erin is an account she does not know. */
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
        // What is listed is the answer of live queries, each opened once, a page's worth from the beginning: no call reads it.
        expect(plugin.asked).toEqual([{ query: "standing" }, { query: "conversations", first: LIST_PAGE, after: null }, { query: "requests", first: LIST_PAGE, after: null }]);
        expect(plugin.made("conversations")).toEqual([]);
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

    it("shows a line that arrived by the answer of the query it has open: nothing is asked again", async () => {
        const plugin = talking();
        await show(plugin);
        const asked = plugin.asked.length;
        const called = plugin.calls.length;
        await say(() => {
            plugin.say(2, "carol", "new plan", NOON + 1000);
            plugin.told();
        });
        expect(rowsOf()).toEqual([hex16(2), hex16(1), hex16(3)]);
        expect(text(find("unread", row(2)!))).toBe("1");
        expect(plugin.asked).toHaveLength(asked);
        expect(plugin.calls).toHaveLength(called);
    });

    it("grows by the plugin's cursor, a page of at most 100 at a time, and stays whole when a line moves across its pages", async () => {
        const plugin = alice();
        // 130 conversations, each with one line: the 1st the latest.
        for (let n = 1; n <= 130; n++) {
            plugin.dm(n, `p${n}`);
            plugin.say(n, `p${n}`, `line ${n}`, NOON - n * 1000);
        }
        const all = Array.from({ length: 130 }, (_, i) => hex16(i + 1));
        const placeOf = (n: number) => (NOON - n * 1000).toString(16).padStart(16, "0") + hex16(n);
        await show(plugin);
        expect(rowsOf()).toEqual(all.slice(0, 50));
        await press(button("Earlier conversations"));
        expect(rowsOf()).toEqual(all.slice(0, 100));
        await press(button("Earlier conversations"));
        // Each press: one more page, from where the page before it ended. The pages before it are not asked for again.
        expect(plugin.asked.filter((a) => a.query === "conversations")).toEqual([
            { query: "conversations", first: 50, after: null },
            { query: "conversations", first: 50, after: placeOf(50) },
            { query: "conversations", first: 50, after: placeOf(100) },
        ]);
        expect(rowsOf()).toEqual(all);
        expect(button("Earlier conversations")).toBeUndefined();
        // (The account's standing, three pages of conversations, one of requests.)
        expect(plugin.open).toBe(5);
        // The last conversation's line arrives: it is first now, and the first page ends one line earlier. What comes
        // after that page is asked for anew from where it ends now, in one page; the two of before are closed.
        await say(() => {
            plugin.say(130, "p130", "now", NOON + 1000);
            plugin.told();
        });
        expect(rowsOf()).toEqual([hex16(130), ...all.slice(0, 129)]);
        expect(plugin.asked.at(-1)).toEqual({ query: "conversations", first: 100, after: placeOf(49) });
        expect(plugin.open).toBe(4);
    });

    it("says the plugin's words when a list's query ends, and opens the lists anew on Try again", async () => {
        const plugin = talking();
        await show(plugin);
        await say(() => {
            plugin.ends = "Chat stopped answering.";
            plugin.told();
        });
        expect(text(find("list")!.querySelector('[role="alert"]'))).toContain("Chat stopped answering.");
        // (What was listed stays drawn.)
        expect(rowsOf()).toEqual([hex16(1), hex16(3), hex16(2)]);
        plugin.ends = "";
        plugin.say(2, "carol", "new plan", NOON + 1000);
        await press(button("Try again", find("list")!));
        expect(find("list")!.querySelector('[role="alert"]')).toBeNull();
        expect(rowsOf()).toEqual([hex16(2), hex16(1), hex16(3)]);
        // (Opened anew, not once more: the two lists, and nothing of before.)
        expect(plugin.open).toBe(2);
    });

    it("says so when there is nothing yet", async () => {
        await show(alice());
        expect(text(find("list-empty"))).toContain("No conversations yet");
        expect(find("nothing")).toBeTruthy();
    });
});

describe("what is shown is not being kept current", () => {
    const mark = () => find("not-live");

    it("is said by one mark, with no sentence, while the plugin's answers say the node sends it no events; and no longer when it does", async () => {
        const plugin = talking();
        await show(plugin);
        expect(mark()).toBeNull();
        await say(() => {
            plugin.followed = false;
            plugin.told();
        });
        expect(text(mark())).toBe("Not live");
        expect(mark()!.getAttribute("role")).toBe("status");
        expect(mark()!.getAttribute("title")).toBeTruthy();
        // (Still the page of before: what is listed stays.)
        expect(rowsOf()).toEqual([hex16(1), hex16(3), hex16(2)]);
        await say(() => {
            plugin.followed = true;
            plugin.told();
        });
        expect(mark()).toBeNull();
    });

    it.each(["stale", "not live"] as const)("is said by the same mark when the plugin's own state is `%s`, on a phone in a conversation too", async (status) => {
        narrow = true;
        const plugin = talking();
        plugin.status_ = status;
        await show(plugin, `/c/${hex16(1)}`);
        expect(find("conversation")).toBeTruthy();
        expect(text(mark())).toBe("Not live");
    });

    it("is looked after when the person does something: the plugin is told when Chat is opened and each time they come back to the list, and at no other time", async () => {
        narrow = true;
        const plugin = talking();
        plugin.followed = false;
        // Opened in a conversation: said once.
        await show(plugin, `/c/${hex16(1)}`);
        expect(plugin.refreshed).toBe(1);
        await go("/new");
        expect(plugin.refreshed).toBe(1);
        await go("/");
        expect(plugin.refreshed).toBe(2);
        // What the plugin answers meanwhile, and time that passes, say nothing.
        await say(() => {
            plugin.say(2, "carol", "new plan", NOON + 1000);
            plugin.told();
        });
        await wait(60);
        expect(plugin.refreshed).toBe(2);
        await go(`/c/${hex16(2)}`);
        expect(plugin.refreshed).toBe(2);
        await press(find("back"));
        expect(plugin.refreshed).toBe(3);
        // Opened at the list: once, not once for the opening and once for the list.
        await act(async () => root.unmount());
        const again = talking();
        await show(again);
        expect(again.refreshed).toBe(1);
    });
});

/** Two accounts' names made anew at each run: one whose number gives the name back, one whose number is a hash (the plugin words that account as `#` and 13 letters, not as it was typed). */
const NAMES = [
    ["readable", readableName("al")],
    ["hashed", hashedName("al")],
] as const;

describe.each(NAMES)("signed in with a %s name", (kind, user) => {
    it("knows the person's own last line in the list, which the plugin names by the account's number", async () => {
        const plugin = new FakePlugin(user).ready().dm(1, "bob").dm(2, "carol");
        expect(plugin.me === user).toBe(kind === "readable");
        plugin.say(1, "bob", "lunch?", NOON - 5000);
        plugin.say(1, plugin.me, "yes", NOON - 4000, { state: "read" });
        plugin.say(2, "carol", "see you then", NOON - 9000);
        await show(plugin);
        expect(rowsOf()).toEqual([hex16(1), hex16(2)]);
        expect(text(row(1))).toContain("You: yes");
        expect(text(row(2))).not.toContain("You:");
    });

    it("knows the other account of a conversation of two, the conversation with oneself, and the person's own reaction", async () => {
        const plugin = new FakePlugin(user).ready().contact("bob", "Bobby").dm(1, "bob");
        plugin.dm(5, plugin.me, { title: "Notes to self", members: [plugin.me] });
        const lunch = plugin.say(1, "bob", "lunch?", NOON - 5000, { reactions: [{ emoji: REACTIONS[0], by: ["bob", plugin.me] }] });
        plugin.say(5, plugin.me, "buy milk", NOON - 4000, { state: "read" });
        await show(plugin, `/c/${hex16(1)}`);
        expect(text(find("conv-title"))).toBe("Bobby");
        expect(accountsIn(document.querySelector(".conv-head"))).toEqual(["bob"]);
        expect(find("huddle-start")).toBeTruthy();
        expect(find("notes-bar")).toBeNull();
        // Their own reaction is theirs: the chip is pressed, and pressing it takes the reaction away.
        const chip = find("reaction", bubble(lunch.id)!)!;
        expect(chip.getAttribute("aria-pressed")).toBe("true");
        await press(chip);
        expect(plugin.made("react")).toEqual([{ conv: hex16(1), target: lunch.id, emoji: REACTIONS[0], on: false }]);
        // Their own typing is nobody else's.
        await say(() => plugin.emit("typing", { conv: hex16(1), account: plugin.me, on: true }));
        expect(find("typing")).toBeNull();
        await say(() => plugin.emit("typing", { conv: hex16(1), account: "bob", on: true }));
        expect(text(find("typing"))).toBe("@bob is typing…");
        // The conversation with oneself: nobody to call, and it says who reads it.
        await go(`/c/${hex16(5)}`);
        expect(text(find("notes-bar"))).toContain("only you read these");
        expect(find("huddle-start")).toBeNull();
    });

    it("knows the person in a group: marked You (and Admin) on its sheet, never offered for removal, and a relay to their own other device is no relay of the conversation", async () => {
        const plugin = new FakePlugin(user).ready().contact("bob").contact("carol");
        plugin.group(3, "Garden", ["bob", plugin.me, "carol"]);
        plugin.direct.add("bob").add("carol");
        const shown = await show(plugin, `/c/${hex16(3)}`);
        await say(() => shown.routed(plugin.me, "relayed"));
        expect(text(find("route"))).toBe("Direct");
        await say(() => shown.routed("carol", "relayed"));
        expect(text(find("route"))).toBe("Relayed");
        await press(find("open-info"));
        const marks = (account: string) => all("member-mark", document.querySelector(`[data-member="${account}"]`)!).map((m) => text(m));
        expect(marks(plugin.me)).toEqual(["You", "Admin"]);
        expect(marks("bob")).toEqual([]);
        expect(all("member-remove").map((b) => b.closest<HTMLElement>("[data-member]")!.dataset.member)).toEqual(["bob", "carol"]);
        // Somebody else is the admin: nobody is offered for removal, and the mark is theirs.
        await say(() => {
            plugin.conv(hex16(3)).admin = "bob";
            plugin.told();
        });
        expect(marks(plugin.me)).toEqual(["You"]);
        expect(marks("bob")).toEqual(["Admin"]);
        expect(all("member-remove")).toEqual([]);
    });
});

// ----------------------------------------------------------- a conversation

describe("a conversation", () => {
    it("marks it read when opened and draws the bubbles under their days, each with how far it got", async () => {
        const plugin = talking();
        const states = ["sending", "waiting", "sent", "delivered", "read", "failed"] as const;
        states.forEach((state, i) => plugin.say(1, "alice", `mine ${state}`, NOON - 3000 + i, { state, note: state === "failed" ? "bob has no chat key" : "" }));
        await show(plugin, `/c/${hex16(1)}`);
        expect(plugin.made("mark_read")).toContainEqual({ conv: hex16(1) });
        // What is drawn of it is the answer of two live queries, each opened once (the thread: a page's worth from its end): no call reads it.
        expect(plugin.asked.filter((a) => a.query === "conversation" || a.query === "messages")).toEqual([
            { query: "conversation", conv: hex16(1) },
            { query: "messages", conv: hex16(1), last: THREAD_PAGE, before: null },
        ]);
        // Read: the list beside it has no count for bob any more.
        expect(find("unread", row(1)!)).toBeNull();
        expect(all("day").map((d) => text(d))).toEqual(["Yesterday", "Today"]);
        expect(bubbles().map((b) => text(b.querySelector(".text")))).toEqual(["are you there?", "yes", "lunch?", "at one", ...states.map((s) => `mine ${s}`)]);
        const mine = bubbles().filter((b) => b.classList.contains("mine"));
        expect(mine.map((b) => b.dataset.state)).toEqual(["read", ...states]);
        expect(mine.slice(1).map((b) => text(find("state", b)))).toEqual(["Sending", "Waiting", "Sent", "Delivered", "Read", "Not sent: bob has no chat key"]);
        // Somebody else's bubble says no state.
        expect(find("state", bubbles()[0])).toBeNull();
        expect(text(find("conv-title"))).toBe("Bobby");
        expect(accountsIn(document.querySelector(".conv-head"))).toEqual(["bob"]);
    });

    it("says to the plugin once that it was opened: not again for its sheet and the way back, and once for the next one", async () => {
        const plugin = talking().dm(9, "erin", { request: true });
        await show(plugin, `/c/${hex16(1)}`);
        expect(plugin.made("opened")).toEqual([{ conv: hex16(1) }]);
        await press(find("open-info"));
        await press(find("info-back"));
        expect(find("conversation")!.dataset.conv).toBe(hex16(1));
        expect(plugin.made("opened")).toEqual([{ conv: hex16(1) }]);
        // The sheet of another, by its address: that conversation is open. A request is one too.
        await go(`/c/${hex16(3)}/info`);
        await go(`/c/${hex16(9)}`);
        // (Open: the account's standing, the two lists, and the one conversation with its one page of lines.)
        expect(plugin.open).toBe(5);
        await go("/");
        // (No conversation is on the screen: its queries are closed.)
        expect(plugin.open).toBe(3);
        await go("/c/nonsense");
        expect(plugin.made("opened")).toEqual([{ conv: hex16(1) }, { conv: hex16(3) }, { conv: hex16(9) }]);
        // Opened again later: said again.
        await go(`/c/${hex16(1)}`);
        expect(plugin.made("opened").at(-1)).toEqual({ conv: hex16(1) });
        expect(plugin.made("opened")).toHaveLength(4);
    });

    it("shows a line that arrives in the open thread, and one in another conversation, while the person does nothing: nothing is asked again", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        const asked = plugin.asked.length;
        const called = commands(plugin).length;
        await say(() => {
            plugin.say(1, "bob", "are you coming?", NOON + 1000);
            plugin.told();
        });
        expect(texts().at(-1)).toBe("are you coming?");
        // (It is on the screen: read, on this device.)
        expect(find("unread", row(1)!)).toBeNull();
        await say(() => {
            plugin.say(2, "carol", "new plan", NOON + 2000);
            plugin.told();
        });
        expect(rowsOf()).toEqual([hex16(2), hex16(1), hex16(3)]);
        expect(text(find("unread", row(2)!))).toBe("1");
        expect(texts()).not.toContain("new plan");
        expect(plugin.asked).toHaveLength(asked);
        expect(commands(plugin)).toHaveLength(called);
    });

    it("sends what was written, and the bubble goes from sending to sent when the plugin answers its lines again", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await type(composer(), "on my way");
        await press(find("send"));
        expect(plugin.made("send_text")).toEqual([{ conv: hex16(1), text: "on my way", reply_to: null, attachments: [] }]);
        expect(composer()!.value).toBe("");
        const sent = plugin.conv(hex16(1)).messages.at(-1)!;
        expect(bubble(sent.id)!.dataset.state).toBe("sending");
        expect(text(find("state", bubble(sent.id)!))).toBe("Sending");
        const asked = plugin.asked.length;
        await say(() => {
            sent.state = "sent";
            plugin.told();
        });
        expect(bubble(sent.id)!.dataset.state).toBe("sent");
        await say(() => {
            sent.state = "delivered";
            plugin.told();
        });
        expect(text(find("state", bubble(sent.id)!))).toBe("Delivered");
        // (Nothing was read for it: not after the command, not at the answers.)
        expect(plugin.asked).toHaveLength(asked);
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
        plugin.call = ((method: string, args: never) => (method === "send_text" ? Promise.reject(new Error("bob has no chat key.")) : call(method as "sync", args))) as typeof plugin.call;
        await type(composer(), "hello?");
        await press(find("send"));
        expect(text(find("composer-error"))).toBe("bob has no chat key.");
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
        const asked = plugin.asked.length;
        await say(() => {
            plugin.conv(hex16(1)).draft = "from my phone";
            plugin.told();
        });
        expect(composer()!.value).toBe("from my phone");
        // Typed here and not given to the plugin yet: what the other device wrote meanwhile does not replace it.
        await type(composer(), "from my phone, and more");
        await say(() => {
            plugin.conv(hex16(1)).draft = "something else";
            plugin.told();
        });
        expect(composer()!.value).toBe("from my phone, and more");
        // (It came with the answers of the conversation's open query: nothing was read for it.)
        expect(plugin.asked).toHaveLength(asked);
        // Typed back to what the plugin last said, and that not given yet either: still what is being written.
        await type(composer(), "something else");
        await say(() => {
            plugin.conv(hex16(1)).draft = "a third thing";
            plugin.told();
        });
        expect(composer()!.value).toBe("something else");
        await wait(DRAFT_MS + 60);
        expect(plugin.conv(hex16(1)).draft).toBe("something else");
        expect(composer()!.value).toBe("something else");
    });

    it("keeps what is written when the plugin's answers to its own drafts come late: an older draft of this composer replaces nothing", async () => {
        const plugin = talking();
        // The conversation's answers are held back from here on, and handed over one at a time.
        const late: (() => void)[] = [];
        let held = false;
        const conversation = plugin.conversation.bind(plugin);
        plugin.conversation = (conv: Hex, tell: (now: Live<ConvInfo | null>) => void) => conversation(conv, (now) => (held ? void late.push(() => tell(now)) : tell(now)));
        await show(plugin, `/c/${hex16(1)}`);
        held = true;
        await type(composer(), "a");
        await wait(DRAFT_MS + 60);
        await type(composer(), "ab");
        await wait(DRAFT_MS + 60);
        expect(plugin.made("set_draft").map((d) => d.text)).toEqual(["a", "ab"]);
        expect(late).toHaveLength(2);
        // The answer to the first draft comes after the second was given: "ab" stays.
        await say(() => late[0]());
        expect(composer()!.value).toBe("ab");
        await say(() => late[1]());
        expect(composer()!.value).toBe("ab");
        // And what another device writes after that is taken as before.
        held = false;
        await say(() => {
            plugin.conv(hex16(1)).draft = "from my phone";
            plugin.told();
        });
        expect(composer()!.value).toBe("from my phone");
    });

    it("says Direct in the conversation's head while every other member has a verified channel, Relayed where a server carries it, and nothing otherwise", async () => {
        const plugin = talking();
        const shown = await show(plugin, `/c/${hex16(1)}`);
        expect(find("route")).toBeNull();
        await say(() => {
            plugin.direct.add("bob");
            plugin.told();
        });
        expect(text(find("route"))).toBe("Direct");
        await say(() => shown.routed("bob", "relayed"));
        expect(text(find("route"))).toBe("Relayed");
        await say(() => {
            plugin.direct.delete("bob");
            plugin.told();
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

    it("draws the conversation's own lines: a group's changes, a missed huddle, changed safety info", async () => {
        const plugin = alice().group(3, "Garden", ["alice", "bob", "carol"], "bob");
        plugin.say(3, "bob", "Garden", NOON - 9000, { kind: "group", note: "created" });
        plugin.say(3, "bob", "carol erin", NOON - 8000, { kind: "group", note: "added" });
        plugin.say(3, "bob", "erin", NOON - 7000, { kind: "group", note: "removed" });
        plugin.say(3, "carol", "", NOON - 6000, { kind: "group", note: "left" });
        plugin.say(3, "alice", "Allotment", NOON - 5000, { kind: "group", note: "renamed" });
        plugin.say(3, "bob", "", NOON - 4000, { kind: "missed", note: "video" });
        plugin.say(3, "alice", "", NOON - 3000, { kind: "missed", note: "" });
        plugin.say(3, "carol", "", NOON - 2000, { kind: "safety" });
        await show(plugin, `/c/${hex16(3)}`);
        const lines = all("system-line");
        expect(lines.map((l) => text(l).replace(/ \d\d:\d\d$/, ""))).toEqual([
            "@bob created the group “Garden”",
            "@bob added @carol and @erin",
            "@bob removed @erin",
            "@carol left the group",
            "You named the group “Allotment”",
            "Missed huddle from @bob",
            "No answer to your huddle",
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

    it("takes earlier messages a page at a time with the plugin's cursors, and never draws more than the bound", async () => {
        const plugin = alice().dm(1, "bob");
        for (let i = 0; i < 300; i++) plugin.say(1, i % 2 ? "bob" : "alice", `line ${i}`, NOON - (300 - i) * 1000);
        await show(plugin, `/c/${hex16(1)}`);
        expect(bubbles()).toHaveLength(THREAD_PAGE);
        expect(texts().at(-1)).toBe("line 299");
        expect(find("latest")).toBeNull();
        await press(find("earlier"));
        // One more page, below the number the first page's answer begins at: the first page is not asked for again.
        expect(pagesOf(plugin)).toEqual([
            [THREAD_PAGE, null],
            [THREAD_PAGE, 260],
        ]);
        expect(bubbles()).toHaveLength(2 * THREAD_PAGE);
        expect(texts()[0]).toBe("line 220");
        for (let i = 0; i < 4; i++) await press(find("earlier"));
        // 240 asked for: the 40 newest are not drawn any more, and there is a way back to them.
        expect(bubbles()).toHaveLength(THREAD_MAX);
        expect(texts()[0]).toBe("line 60");
        expect(texts().at(-1)).toBe("line 259");
        expect(pagesOf(plugin).slice(-2)).toEqual([
            [100, 260],
            [100, 160],
        ]);
        // (Open now: the account's standing, the two lists, the conversation, and those two pages. What was open before is closed.)
        expect(plugin.open).toBe(6);
        // A line that comes while the window is moved up: the same lines are drawn, and nothing is asked for it.
        const asked = plugin.asked.length;
        await say(() => {
            plugin.say(1, "bob", "line 300", NOON + 1000);
            plugin.told();
        });
        expect(bubbles()).toHaveLength(THREAD_MAX);
        expect(texts()[0]).toBe("line 60");
        expect(texts().at(-1)).toBe("line 259");
        expect(plugin.asked).toHaveLength(asked);
        await press(find("latest"));
        expect(bubbles()).toHaveLength(THREAD_PAGE);
        expect(texts().at(-1)).toBe("line 300");
        expect(find("latest")).toBeNull();
        expect(pagesOf(plugin).at(-1)).toEqual([THREAD_PAGE, null]);
        for (const [last] of pagesOf(plugin)) expect(last).toBeLessThanOrEqual(100);
    });

    it("stays at its end as lines come, the window as long as it was; and reaches the lines before a line that was deleted", async () => {
        const plugin = alice().dm(1, "bob");
        for (let i = 0; i < 100; i++) plugin.say(1, "bob", `line ${i}`, NOON - (100 - i) * 1000);
        // (Deleted on this device before: the numbers 20 ... 59 are no lines any more.)
        plugin.conv(hex16(1)).messages = plugin.conv(hex16(1)).messages.filter((m) => m.n < 20 || m.n >= 60);
        await show(plugin, `/c/${hex16(1)}`);
        expect(texts()).toEqual(Array.from({ length: 40 }, (_, i) => `line ${60 + i}`));
        await say(() => {
            plugin.say(1, "bob", "line 100", NOON + 1000);
            plugin.told();
        });
        expect(texts()).toEqual(Array.from({ length: 40 }, (_, i) => `line ${61 + i}`));
        // Earlier: the forty numbers before the window hold one line (60); the twenty before those are asked for, and the thread begins there.
        await press(find("earlier"));
        expect(texts()).toEqual([...Array.from({ length: 20 }, (_, i) => `line ${i}`), ...Array.from({ length: 41 }, (_, i) => `line ${60 + i}`)]);
        expect(find("earlier")).toBeNull();
    });

    it("finds the message a reply answers further up than is drawn, a page at a time; and says so when it is not there", async () => {
        const plugin = alice().dm(1, "bob");
        for (let i = 0; i < 400; i++) plugin.say(1, "bob", `line ${i}`, NOON - (400 - i) * 1000);
        const lines = plugin.conv(hex16(1)).messages;
        const near = plugin.say(1, "alice", "about line 290", NOON + 1000, { state: "read", reply_to: lines[290].id, reply_preview: "line 290" });
        const far = plugin.say(1, "alice", "about line 10", NOON + 2000, { state: "read", reply_to: lines[10].id, reply_preview: "line 10" });
        await show(plugin, `/c/${hex16(1)}`);
        expect(bubble(lines[290].id)).toBeNull();
        await press(find("reply-quote", bubble(near.id)!));
        // Two pages further up it is drawn, and no page more was asked for.
        expect(bubble(lines[290].id)!.classList.contains("found")).toBe(true);
        expect(pagesOf(plugin)).toEqual([
            [THREAD_PAGE, null],
            [THREAD_PAGE, 362],
            [THREAD_PAGE, 322],
        ]);
        expect(find("conversation-error")).toBeNull();
        // One that is further up than is looked for (five pages from where the window stands): said, and no page more is asked for.
        await press(find("reply-quote", bubble(far.id)!));
        expect(text(find("conversation-error"))).toBe("That message is not on this device any more.");
        expect(bubble(lines[10].id)).toBeNull();
        // (Five times a page's worth further up: 282 - 5 * 40.)
        expect(texts()[0]).toBe("line 82");
        const asked = plugin.asked.length;
        await settle();
        expect(plugin.asked).toHaveLength(asked);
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
        expect(find("huddle-start")).toBeNull();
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
        // (Later work is asked for by the plugin's event: a count that the standing says anew starts nothing.)
        await say(() => {
            plugin.pending = 3;
            plugin.told();
        });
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
        // (Its sheet says the same.)
        await go(`/c/${hex16(77)}/info`);
        expect(text(find("info"))).toBe("There is no such conversation.");
    });

    it("draws a conversation the plugin did not have when its address was opened, once it has it", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(77)}`);
        expect(find("conversation-missing")).toBeTruthy();
        await say(() => {
            plugin.dm(77, "erin");
            plugin.say(77, "erin", "hello", NOON + 1000);
            plugin.told();
        });
        expect(find("conversation-missing")).toBeNull();
        expect(find("conversation")!.dataset.conv).toBe(hex16(77));
        expect(texts()).toEqual(["hello"]);
    });

    it("says that there are no messages only once the plugin answered that there are none; and its words where it does not answer the lines", async () => {
        const plugin = talking().dm(4, "erin");
        // The thread's answers are held back, and handed over when the test says.
        const late: (() => void)[] = [];
        const messages = plugin.messages.bind(plugin);
        plugin.messages = (conv: Hex, last: number, before: number | null, tell: (now: Live<ThreadPage>) => void) => messages(conv, last, before, (now) => void late.push(() => tell(now)));
        await show(plugin, `/c/${hex16(4)}`);
        expect(text(find("conv-title"))).toBe("Erin Vale");
        expect(text(find("log"))).toBe("");
        await say(() => late.shift()!());
        expect(text(find("log"))).toBe("No messages yet.");
        // Another conversation, whose lines the plugin does not answer: its words, under who it is with.
        plugin.messages = (_conv: Hex, _last: number, _before: number | null, tell: (now: Live<ThreadPage>) => void) => {
            tell({ data: undefined, error: "Chat could not read these messages.", pending: false, followed: false });
            return () => undefined;
        };
        await go(`/c/${hex16(1)}`);
        expect(text(find("conv-title"))).toBe("Bobby");
        expect(text(find("log")!.querySelector('[role="alert"]'))).toBe("Chat could not read these messages.");
        expect(text(find("log"))).not.toContain("No messages yet.");
    });

    it("says the plugin's words when it stops answering a conversation, in place of what it showed of it", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await say(() => {
            plugin.ends = "Chat was updated. Reload this page.";
            plugin.told();
        });
        expect(text(find("conversation-missing"))).toContain("Chat was updated. Reload this page.");
        expect(find("composer")).toBeNull();
        // Its sheet: the same words.
        plugin.ends = "";
        await go(`/c/${hex16(3)}/info`);
        expect(text(find("group-count"))).toBe("3 members");
        await say(() => {
            plugin.ends = "Chat was updated. Reload this page.";
            plugin.told();
        });
        expect(text(find("info")!.querySelector('[role="alert"]'))).toBe("Chat was updated. Reload this page.");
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
        expect(find("huddle-start")).toBeNull();
        expect(plugin.made("attachment")).toEqual([]);
        expect(plugin.made("mark_read")).toEqual([]);
        expect(text(find("request-bar"))).toContain("@erin is not in your contacts");
    });

    it("draws no attachment of a request even if the plugin's line names one", async () => {
        const plugin = asked();
        const messages = plugin.messages.bind(plugin);
        // A plugin that tells of the attachment anyway.
        const named = [{ index: 0, name: "me.png", mime: "image/png", size: 3 }];
        plugin.messages = (conv, last, before, tell) =>
            messages(conv, last, before, (now) => tell(now.data ? { ...now, data: { ...now.data, rows: now.data.rows.map((row) => ({ ...row, line: { ...row.line, attachments: named } })) } } : now));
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

    it("is all there is: the list does not say that there is nothing", async () => {
        const plugin = alice().dm(9, "erin", { request: true });
        plugin.say(9, "erin", "hello, I found your account", NOON - 500);
        await show(plugin);
        expect(all("request-row")).toHaveLength(1);
        expect(find("list-empty")).toBeNull();
    });

    it("counts as one on the phone's tab, beside what is unread in the conversations", async () => {
        narrow = true;
        await show(asked());
        expect(text(find("tabs"))).toBe("Chats (5)New messageNew group");
    });

    it("is gone when deleted", async () => {
        const plugin = asked();
        await show(plugin);
        await press(button("Delete", find("request-row")!));
        expect(plugin.made("decline_request")).toEqual([{ conv: hex16(9) }]);
        expect(find("requests")).toBeNull();
        expect(rowsOf()).not.toContain(hex16(9));
    });

    it("is accepted or deleted where it is open: the composer comes by the plugin's answer, and a deletion says nothing of a missing conversation on its way to the list", async () => {
        const plugin = asked().dm(8, "frank", { request: true });
        plugin.say(8, "frank", "hi", NOON - 400);
        await show(plugin, `/c/${hex16(9)}`);
        const asking = plugin.asked.length;
        await press(button("Accept", find("request-bar")!));
        expect(plugin.made("accept_request")).toEqual([{ conv: hex16(9) }]);
        expect(find("request-bar")).toBeNull();
        expect(find("composer")).toBeTruthy();
        expect(find("attachment-picture")).toBeTruthy();
        // (No query was opened for it: the open ones answered.)
        expect(plugin.asked).toHaveLength(asking);
        // The other one, deleted: the plugin has it no more at once, and its call answers later.
        await go(`/c/${hex16(8)}`);
        const call = plugin.call.bind(plugin);
        let answer = () => undefined as void;
        plugin.call = ((method: string, args: never) =>
            method === "decline_request" ? call(method as "decline_request", args).then((result) => new Promise((done) => (answer = () => done(result)))) : call(method as "sync", args)) as typeof plugin.call;
        await press(button("Delete", find("request-bar")!));
        expect(plugin.convs.some((c) => c.conv === hex16(8))).toBe(false);
        expect(find("conversation-missing")).toBeNull();
        expect(text(document.body)).not.toContain("There is no such conversation.");
        await say(() => answer());
        expect(find("conversation")).toBeNull();
        expect(find("nothing")).toBeTruthy();
    });
});

// ------------------------------------------------------------ new message

describe("a new message", () => {
    const people = () => all("person").map((p) => p.dataset.person);
    const person = (account: string) => document.querySelector<HTMLElement>(`[data-testid="person"][data-person="${account}"]`);

    it("offers the account itself first, then the people it knows with their names; one who never opened Chat can be written to", async () => {
        const plugin = talking();
        await show(plugin, "/new");
        expect(plugin.made("people")).toContainEqual({ filter: "" });
        expect(people()).toEqual(["alice", "bob", "carol", "dave"]);
        expect(text(person("alice"))).toBe("Notes to self@aliceFor you alone, kept on this device");
        expect(text(person("bob"))).toBe("Bobby@bob");
        expect(text(person("carol"))).toBe("Carol Jones@carol");
        expect(person("dave")!.getAttribute("aria-disabled")).toBeNull();
        expect(text(person("dave"))).toBe("@dave@dave has not opened Chat yet, so there is no key to seal a message to. You can write now: the message waits on this device and is sent the first time they open Chat.");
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
        // 2. An account that exists and never opened Chat: what is true today, and what will happen.
        await type(filter(), "frank");
        expect(people()).toEqual(["frank"]);
        expect(find("person-gone")).toBeNull();
        expect(text(find("person-waits"))).toBe(
            "@frank has not opened Chat yet, so there is no key to seal a message to. You can write now: the message waits on this device and is sent the first time they open Chat.",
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

    it("writes to an account that never opened Chat: the message waits, and goes when they open it", async () => {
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
        expect(text(find("state", sent))).toBe("Waiting: frank has not opened Chat yet. This waits on this device and is sent the first time they open Chat.");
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
        expect(find("huddle-start")).toBeNull();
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
        // Nobody is put in a group before they have opened Chat, and the account itself is in it already.
        expect(person("dave")!.getAttribute("aria-disabled")).toBe("true");
        expect(text(person("dave"))).toBe("@daveHas not opened Chat yet: can be added after they do");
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
        expect(find("huddle-start")).toBeNull();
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

// ------------------------------------------------------------------ a huddle

describe("a huddle", () => {
    const BOB = hex16(1);
    const GARDEN = hex16(3);
    const panel = () => find("huddle");
    const mini = () => find("huddle-mini");
    const seat = (account: string) => document.querySelector<HTMLElement>(`[data-testid="huddle-person"][data-account="${account}"]`);
    const seats = () => all("huddle-person").map((it) => [it.dataset.account, it.dataset.state]);
    const tile = (account: string) => document.querySelector<HTMLElement>(`[data-testid="huddle-tile"][data-account="${account}"]`);
    const tiles = () => all("huddle-tile").map((it) => [it.dataset.account, it.dataset.pictured]);
    const control = (id: string, within: ParentNode = document) => find<HTMLButtonElement>(`huddle-${id}`, within);
    const faces = (within: Element | null) => Array.from(within?.querySelectorAll<HTMLElement>("[data-face]") ?? [], (face) => face.dataset.face);
    /** What a control that is held back says is why: the words of the element it names; undefined where it names none that is on the page. */
    const reasonOf = (el: Element | null) => {
        const id = el?.getAttribute("aria-describedby");
        const named = id ? document.getElementById(id) : null;
        return named ? text(named) : undefined;
    };
    const lastLine = () => text(all("system-line").at(-1) ?? null).replace(/ \d\d:\d\d$/, "");
    /** The call the plugin last told this device of. */
    const callOf = (plugin: FakePlugin) => [...plugin.huddles.keys()].at(-1)!;
    /** alice and bob, in the conversation of the two, connected: alice rang, bob answered. */
    const two = async (plugin: FakePlugin, verified = true) => {
        const shown = await show(plugin, `/c/${BOB}`);
        await press(find("huddle-start"));
        const call = callOf(plugin);
        await say(() => (plugin.answered(call), plugin.connected(call, verified)));
        return { ...shown, call };
    };
    /** alice in the garden group's huddle with bob and carol, connected: it was on, and she joined. */
    const three = async (plugin: FakePlugin) => {
        const shown = await show(plugin, `/c/${GARDEN}`);
        let call = "";
        await say(() => void (call = plugin.huddleOn(3, ["bob", "carol"])));
        await press(control("join"));
        await say(() => plugin.connected(call));
        return { ...shown, call };
    };

    it("is started by the one control of the conversation's head, sound only, and rings the other of a conversation of two", async () => {
        const plugin = talking();
        const { pressed } = await show(plugin, `/c/${BOB}`);
        expect(panel()).toBeNull();
        await press(find("huddle-start"));
        expect(pressed).toContain("start audio");
        expect(plugin.made("call_start")).toEqual([{ conv: BOB, video: false }]);
        expect(panel()!.dataset.state).toBe("ringing-out");
        expect(text(find("huddle-said"))).toBe("Ringing…");
        // Who is rung is drawn as not here yet; the person's own seat is the last.
        expect(seats()).toEqual([["bob", "ringing"], ["alice", "on"]]);
        // While it rings here the head offers no second one, and nothing is drawn twice.
        expect(find("huddle-start")).toBeNull();
        expect(mini()).toBeNull();
        expect(find("huddle-verified") ?? find("huddle-unverified")).toBeNull();
    });

    it("in a group is on at once with nobody else yet, and the group's row says so", async () => {
        const plugin = talking();
        await show(plugin, `/c/${GARDEN}`);
        expect(find("row-huddle")).toBeNull();
        await press(find("huddle-start"));
        expect(plugin.made("call_start")).toEqual([{ conv: GARDEN, video: false }]);
        expect(panel()!.dataset.state).toBe("active");
        expect(text(find("huddle-said"))).toBe("Waiting for others…");
        expect(seats()).toEqual([["alice", "on"]]);
        // (Nobody else: nothing to say of anybody's verification.)
        expect(find("huddle-verified") ?? find("huddle-unverified")).toBeNull();
        expect(text(find("row-huddle-count", row(3)!))).toBe("1");
        expect(find("row-huddle", row(1)!)).toBeNull();
        // Somebody joins: they are drawn, nothing waits any more, and the row counts them.
        await say(() => plugin.joins(3, "bob"));
        expect(seats()).toEqual([["bob", "on"], ["alice", "on"]]);
        expect(find("huddle-said")).toBeNull();
        expect(text(find("row-huddle-count", row(3)!))).toBe("2");
    });

    it("says the plugin's words when a huddle cannot be started, and goes on when typing cannot be told", async () => {
        const plugin = talking();
        plugin.built = false;
        await show(plugin, `/c/${BOB}`);
        await press(find("huddle-start"));
        expect(text(find("conversation-error"))).toBe("The huddle could not be started: not built yet");
        expect(panel()).toBeNull();
        expect(find("huddle-start")).toBeTruthy();
        await type(composer(), "still works");
        await press(find("send"));
        expect(plugin.made("send_text").map((s) => s.text)).toEqual(["still works"]);
        expect(find("composer-error")).toBeNull();
    });

    it("rings with Join and Decline; joined, it has Mute, Camera, Share screen and Leave, pressed on the module", async () => {
        const plugin = talking();
        const { pressed } = await show(plugin, `/c/${BOB}`);
        let call = "";
        await say(() => void (call = plugin.rings(1)));
        expect(panel()!.dataset.state).toBe("ringing-in");
        expect(text(panel()!.querySelector(".huddle-head"))).toBe("Incoming huddle");
        // Who rings is there; the person is not in it yet and has nothing to mute or leave.
        expect(seats()).toEqual([["bob", "on"]]);
        expect([control("mute"), control("camera"), control("screen"), control("leave")]).toEqual([null, null, null, null]);
        expect(find("huddle-start")).toBeNull();
        // The call's sound has its element from the moment the call is told of.
        expect(pressed).toContain(`attach ${call}`);
        await press(control("join"));
        expect(pressed).toContain(`accept ${call}`);
        expect(plugin.made("call_accept")).toEqual([{ call }]);
        expect(panel()!.dataset.state).toBe("connecting");
        expect(text(find("huddle-said"))).toBe("Connecting…");
        expect(seats()).toEqual([["bob", "connecting"], ["alice", "on"]]);
        expect([control("join"), control("decline")]).toEqual([null, null]);
        // Nothing is said of verified while the connection is made: not of the huddle, and not on a seat.
        expect(find("huddle-verified") ?? find("huddle-unverified") ?? find("seat-unverified")).toBeNull();
        await say(() => plugin.connected(call));
        expect(panel()!.dataset.state).toBe("active");
        expect(seats()).toEqual([["bob", "on"], ["alice", "on"]]);
        expect(find("huddle-said")).toBeNull();
        // Each control is a toggle that says its one word, pressed or not.
        expect(["mute", "camera", "screen", "leave"].map((id) => text(control(id)))).toEqual(["Mute", "Camera", "Share screen", "Leave"]);
        expect(["mute", "camera", "screen"].map((id) => control(id)!.getAttribute("aria-pressed"))).toEqual(["false", "false", "false"]);
        await press(control("mute"));
        expect(pressed.at(-1)).toBe("muted true");
        expect(control("mute")!.getAttribute("aria-pressed")).toBe("true");
        expect(find("seat-muted", seat("alice")!)).toBeTruthy();
        await press(control("mute"));
        expect(pressed.at(-1)).toBe("muted false");
        expect(find("seat-muted", seat("alice")!)).toBeNull();
        await press(control("camera"));
        expect(pressed).toContain("camera true");
        expect(control("camera")!.getAttribute("aria-pressed")).toBe("true");
        await press(control("screen"));
        expect(pressed).toContain("screen true");
        expect(control("screen")!.getAttribute("aria-pressed")).toBe("true");
        await press(control("leave"));
        expect(pressed).toContain(`hangup ${call}`);
        expect(plugin.made("call_hangup")).toEqual([{ call }]);
        // The person left by their own press: nothing is said of an end. Bob is still in it, and the head says so.
        expect(panel()).toBeNull();
        expect(text(find("huddle-count"))).toBe("1 in a huddle");
        expect(await left()).toEqual([]);
    });

    it("declines a ring, and nothing is left of it", async () => {
        const plugin = talking();
        const { pressed } = await show(plugin, `/c/${BOB}`);
        let call = "";
        await say(() => void (call = plugin.rings(1)));
        await press(control("decline"));
        expect(pressed).toContain(`decline ${call}`);
        expect(plugin.made("call_decline")).toEqual([{ call }]);
        expect(plugin.made("call_accept")).toEqual([]);
        expect(panel()).toBeNull();
        expect(find("huddle-on")).toBeNull();
        expect(find("huddle-start")).toBeTruthy();
    });

    it("leaves the thread's own line where nobody answered, and says nothing else of that end", async () => {
        const plugin = talking();
        await show(plugin, `/c/${BOB}`);
        let call = "";
        await say(() => void (call = plugin.rings(1)));
        await say(() => plugin.unanswered(call));
        expect(panel()).toBeNull();
        expect(lastLine()).toBe("Missed huddle from @bob");
        // The person's own ring that nobody answered.
        await press(find("huddle-start"));
        await say(() => plugin.unanswered(callOf(plugin)));
        expect(panel()).toBeNull();
        expect(lastLine()).toBe("No answer to your huddle");
        expect(find("huddle-start")).toBeTruthy();
    });

    it("says an end that has a reason, with the way to dismiss it, and a new one can be started at once", async () => {
        const plugin = talking();
        await show(plugin, `/c/${BOB}`);
        await press(find("huddle-start"));
        await say(() => plugin.declined(callOf(plugin)));
        expect(panel()!.dataset.state).toBe("ended");
        expect([text(panel()!.querySelector(".huddle-head")), text(find("huddle-said"))]).toEqual(["Huddle ended", "declined"]);
        expect([control("leave"), control("mute"), find("huddle-people")]).toEqual([null, null, null]);
        expect(find<HTMLButtonElement>("huddle-start")!.disabled).toBe(false);
        await press(find("huddle-dismiss"));
        expect(panel()).toBeNull();
        // One that ends while the person is in it, for a reason of the plugin's.
        await press(find("huddle-start"));
        await say(() => plugin.over(callOf(plugin), "the connection could not be made"));
        expect(text(find("huddle-said"))).toBe("the connection could not be made");
    });

    it("draws two people with sound only as both faces: who speaks, who is muted, and no picture", async () => {
        const plugin = talking();
        const { rtc, call } = await two(plugin);
        expect(seats()).toEqual([["bob", "on"], ["alice", "on"]]);
        // Each as the app names people: the name Contacts has, and "You".
        expect([text(seat("bob")!.querySelector(".huddle-name")), text(seat("alice")!.querySelector(".huddle-name"))]).toEqual(["Bobby", "You"]);
        expect(find("huddle-stage")).toBeNull();
        expect([seat("bob")!.dataset.speaking, seat("alice")!.dataset.speaking]).toEqual(["0", "0"]);
        await say(() => rtc.person(call, "bob", { speaking: true }));
        expect([seat("bob")!.dataset.speaking, seat("alice")!.dataset.speaking]).toEqual(["1", "0"]);
        await say(() => rtc.person(call, "bob", { speaking: false, muted: true }));
        expect(seat("bob")!.dataset.speaking).toBe("0");
        expect([!!find("seat-muted", seat("bob")!), !!find("seat-muted", seat("alice")!)]).toEqual([true, false]);
        // The person's own: they are drawn as speaking only while they can be heard.
        await say(() => rtc.mine(call, { speaking: true }));
        expect([seat("bob")!.dataset.speaking, seat("alice")!.dataset.speaking]).toEqual(["0", "1"]);
        await press(control("mute"));
        expect(seat("alice")!.dataset.speaking).toBe("0");
    });

    it("says Verified only from the plugin's flag, and Not verified, with who is not, while it is not", async () => {
        const plugin = talking();
        const { rtc, call } = await two(plugin, false);
        expect(text(find("huddle-unverified"))).toBe("Not verified");
        expect(find("huddle-verified")).toBeNull();
        expect(find("seat-unverified", seat("bob")!)).toBeTruthy();
        expect(find("seat-unverified", seat("alice")!)).toBeNull();
        // What the module knows of the connection says nothing about who is at the other end.
        await say(() => rtc.routed("bob", "direct"));
        expect(find("huddle-verified")).toBeNull();
        await say(() => plugin.verifies(call, "bob", true));
        expect(text(find("huddle-verified"))).toBe("Verified");
        expect([find("huddle-unverified"), find("seat-unverified")]).toEqual([null, null]);
        await say(() => plugin.verifies(call, "bob", false));
        expect([find("huddle-verified"), !!find("huddle-unverified")]).toEqual([null, true]);
    });

    it("marks the one of several who is not verified, and the huddle is verified only when all are", async () => {
        const plugin = talking();
        const { call } = await three(plugin);
        expect(text(find("huddle-verified"))).toBe("Verified");
        await say(() => plugin.verifies(call, "carol", false));
        expect(find("huddle-verified")).toBeNull();
        expect([!!find("seat-unverified", seat("bob")!), !!find("seat-unverified", seat("carol")!)]).toEqual([false, true]);
        // Somebody new is not verified until the plugin says so.
        await say(() => plugin.verifies(call, "carol", true));
        plugin.conv(GARDEN).members.push("erin");
        await say(() => plugin.joins(3, "erin"));
        expect(find("huddle-verified")).toBeNull();
        expect(all("seat-unverified").map((mark) => mark.closest<HTMLElement>("[data-account]")!.dataset.account)).toEqual(["erin"]);
    });

    it("says how a connection travels inside Details, closed, and nowhere else", async () => {
        const plugin = talking();
        const { rtc, call } = await two(plugin);
        const details = find("huddle-details")!;
        expect([details.tagName, details.hasAttribute("open")]).toEqual(["DETAILS", false]);
        expect(text(details.querySelector("summary"))).toBe("Details");
        expect(find("details-route")).toBeNull();
        await say(() => rtc.routed("bob", "relayed"));
        expect([text(find("details-verified", details)), text(find("details-route", details))]).toEqual(["Verified", "Relayed"]);
        const outside = panel()!.cloneNode(true) as HTMLElement;
        outside.querySelector("details")!.remove();
        expect(text(outside)).not.toMatch(/relay|direct/i);
        await say(() => rtc.routed("bob", "direct"));
        expect(text(find("details-route", details))).toBe("Direct");
        // A line for each other person, none for the person themselves; and of each what the plugin says.
        expect(Array.from(find("huddle-details")!.querySelectorAll<HTMLElement>("li"), (li) => li.dataset.account)).toEqual(["bob"]);
        await say(() => plugin.verifies(call, "bob", false));
        expect(text(find("details-verified", find("huddle-details")!))).toBe("Not verified");
    });

    it("draws everybody's tile once anybody sends a picture: the camera where it is on, the face where it is off, the person's own", async () => {
        const plugin = talking();
        const { rtc, pressed, call } = await three(plugin);
        expect(find("huddle-stage")).toBeNull();
        expect(seats()).toEqual([["bob", "on"], ["carol", "on"], ["alice", "on"]]);
        await say(() => rtc.person(call, "bob", { camera: true }));
        expect(find("huddle-stage")!.dataset.layout).toBe("grid");
        // (Nobody is drawn twice.)
        expect(find("huddle-people")).toBeNull();
        expect(tiles()).toEqual([["bob", "1"], ["carol", "0"], ["alice", "0"]]);
        // The module is handed bob's tile for bob's camera, and no other.
        expect(pressed.filter((p) => p.startsWith(`attach ${call} `))).toEqual([`attach ${call} camera bob`]);
        expect([!!tile("bob")!.querySelector('[data-made-up="camera"]'), tile("carol")!.querySelector("[data-made-up]"), !!find("identicon", tile("carol")!)]).toEqual([true, null, true]);
        expect(["bob", "carol", "alice"].map((account) => text(tile(account)!.querySelector("figcaption")))).toEqual(["Bobby", "Carol Jones", "You"]);
        // The person's own camera: their own tile.
        await press(control("camera"));
        expect(tile("alice")!.dataset.pictured).toBe("1");
        expect(pressed).toContain(`attach ${call} camera alice`);
        // Who is muted and who speaks is said on their tile.
        await say(() => rtc.person(call, "carol", { muted: true }));
        await say(() => rtc.person(call, "bob", { speaking: true }));
        expect(["bob", "carol", "alice"].map((account) => [!!find("seat-muted", tile(account)!), tile(account)!.dataset.speaking])).toEqual([[false, "1"], [true, "0"], [false, "0"]]);
        // A camera that goes off: its element is given back, and the face is drawn.
        await say(() => rtc.person(call, "bob", { camera: false }));
        expect(pressed).toContain(`detach ${call} camera bob`);
        expect([tile("bob")!.dataset.pictured, tile("bob")!.querySelector("[data-made-up]"), !!tile("bob")!.querySelector(".face")]).toEqual(["0", null, true]);
        // The last picture gone: the faces in a row again.
        await press(control("camera"));
        expect(find("huddle-stage")).toBeNull();
        expect(seats()).toEqual([["bob", "on"], ["carol", "on"], ["alice", "on"]]);
    });

    it("draws a shared screen first and by itself, with everybody's tile after it, and the person's own as theirs", async () => {
        const plugin = talking();
        const { rtc, pressed, call } = await three(plugin);
        await say(() => rtc.person(call, "carol", { screen: true, speaking: true }));
        const stage = find("huddle-stage")!;
        expect(stage.dataset.layout).toBe("screen");
        const screen = find("huddle-shared")!;
        // (Who speaks is marked on their own tile, not on the screen they share.)
        expect([screen.dataset.speaking, tile("carol")!.dataset.speaking]).toEqual(["0", "1"]);
        expect([screen.dataset.account, !!screen.querySelector('[data-made-up="screen"]'), text(screen.querySelector("figcaption"))]).toEqual(["carol", true, "Carol Jones’s screen"]);
        expect(pressed).toContain(`attach ${call} screen carol`);
        expect(stage.firstElementChild).toBe(screen);
        expect(all("huddle-shared")).toHaveLength(1);
        expect(tiles()).toEqual([["bob", "0"], ["carol", "0"], ["alice", "0"]]);
        // The person shares theirs: it is drawn when it is the one shared.
        await press(control("screen"));
        expect(pressed).toContain("screen true");
        await say(() => rtc.person(call, "carol", { screen: false }));
        expect([find("huddle-shared")!.dataset.account, text(find("huddle-shared")!.querySelector("figcaption"))]).toEqual(["alice", "Your screen"]);
        await press(control("screen"));
        expect(find("huddle-stage")).toBeNull();
    });

    it("says in the head and in the row that a group's huddle is on without the person: who, how many, and Join joins it", async () => {
        const plugin = talking();
        await show(plugin, `/c/${GARDEN}`);
        expect([find("huddle-on"), find("row-huddle")]).toEqual([null, null]);
        let call = "";
        await say(() => void (call = plugin.huddleOn(3, ["bob", "carol"])));
        const on = find("huddle-on")!;
        expect(text(find("huddle-count", on))).toBe("2 in a huddle");
        expect(faces(on)).toEqual(["bob", "carol"]);
        // (Join is the one way in: the head offers no start beside it.)
        expect(find("huddle-start")).toBeNull();
        expect(panel()).toBeNull();
        const mark = find("row-huddle", row(3)!)!;
        expect([text(find("row-huddle-count", mark)), faces(mark)]).toEqual(["2", ["bob", "carol"]]);
        expect(find("row-huddle", row(1)!)).toBeNull();
        // Somebody leaves: the head and the row follow.
        await say(() => plugin.leaves(3, "bob"));
        expect([text(find("huddle-count")), faces(find("huddle-on")), text(find("row-huddle-count"))]).toEqual(["1 in a huddle", ["carol"], "1"]);
        const join = control("join")!;
        expect([join.disabled, text(join)]).toEqual([false, "Join"]);
        await press(join);
        expect(plugin.made("call_accept")).toEqual([{ call }]);
        expect(find("huddle-on")).toBeNull();
        expect(panel()!.dataset.state).toBe("connecting");
        expect(seats()).toEqual([["carol", "connecting"], ["alice", "on"]]);
    });

    it("is over when the last one has left: the head has its one control again", async () => {
        const plugin = talking();
        await show(plugin, `/c/${GARDEN}`);
        await say(() => plugin.huddleOn(3, ["carol"]));
        expect(find("huddle-on")).toBeTruthy();
        await say(() => plugin.leaves(3, "carol"));
        expect([find("huddle-on"), find("row-huddle")]).toEqual([null, null]);
        expect(find("huddle-start")).toBeTruthy();
    });

    it("holds Join back where the huddle is full, with the reason beside it, and says the plugin's refusal where it was full after all", async () => {
        const plugin = talking();
        plugin.group(7, "Choir", ["alice", "bob", "carol", "dave", "erin"]);
        await show(plugin, `/c/${hex16(7)}`);
        await say(() => plugin.huddleOn(7, ["bob", "carol", "dave"]));
        expect([control("join")!.disabled, find("huddle-full"), control("join")!.getAttribute("aria-describedby")]).toEqual([false, null, null]);
        await say(() => plugin.joins(7, "erin"));
        expect(text(find("huddle-count"))).toBe("4 in a huddle");
        expect([control("join")!.disabled, reasonOf(control("join"))]).toEqual([true, "Full"]);
        await press(control("join"));
        expect(plugin.made("call_accept")).toEqual([]);
        // A seat is free again.
        await say(() => plugin.leaves(7, "dave"));
        expect([control("join")!.disabled, find("huddle-full")]).toEqual([false, null]);
        // Somebody took it before this page was told: the plugin refuses, and its words are said.
        plugin.conv(hex16(7)).huddle!.people.push("dave");
        await press(control("join"));
        expect(text(find("conversation-error"))).toBe("The huddle could not be joined: this huddle is full");
        expect(panel()).toBeNull();
        expect(await left()).toEqual([]);
    });

    it("holds back a control this device cannot use, with the reason beside it, and offers the way to Home's setting only for Home's", async () => {
        const plugin = talking();
        const { rtc, pressed, settings } = await two(plugin);
        expect(all("huddle-why")).toEqual([]);
        expect(["mute", "camera", "screen"].map((id) => control(id)!.disabled)).toEqual([false, false, false]);
        // Home's setting holds both back: said once, for both.
        await say(() => rtc.devices({ microphone: "not-allowed", camera: "not-allowed" }));
        expect(["mute", "camera", "screen", "leave"].map((id) => control(id)!.disabled)).toEqual([true, true, false, false]);
        expect(all("huddle-why").map((why) => text(why.querySelector("span")))).toEqual(["Microphone and camera are off for Chat"]);
        expect([reasonOf(control("mute")), reasonOf(control("camera"))]).toEqual(["Microphone and camera are off for Chat Settings", "Microphone and camera are off for Chat Settings"]);
        // (Who cannot be heard is drawn as muted: the control, and the person's own seat.)
        expect(control("mute")!.getAttribute("aria-pressed")).toBe("true");
        expect(all("huddle-person").map((it) => [it.dataset.account, it.dataset.muted])).toEqual([["bob", "0"], ["alice", "1"]]);
        const before = pressed.length;
        await press(control("mute"));
        await press(control("camera"));
        expect(pressed.slice(before)).toEqual([]);
        await press(find("huddle-settings"));
        expect(settings()).toBe(1);
        // The browser refused the camera: its own reason, and no way to Home's setting, which would not help.
        await say(() => rtc.devices({ microphone: "ok", camera: "refused" }));
        expect([control("mute")!.disabled, control("mute")!.getAttribute("aria-pressed"), control("camera")!.disabled, seat("alice")!.dataset.muted]).toEqual([false, "false", true, "0"]);
        expect([reasonOf(control("camera")), find("huddle-settings")]).toEqual(["This browser blocked the camera", null]);
        // Each kind of refusal has its own line.
        await say(() => rtc.devices({ microphone: "refused", camera: "not-allowed", screen: "unsupported" }));
        expect([reasonOf(control("mute")), reasonOf(control("camera")), reasonOf(control("screen"))]).toEqual(["This browser blocked the microphone", "Camera is off for Chat Settings", "This browser has no screen sharing"]);
        expect(all("huddle-why").map((why) => why.dataset.devices)).toEqual(["camera", "microphone", "screen"]);
    });

    it("says the reason without a way to the setting where the page has none to offer", async () => {
        const plugin = talking();
        const { rtc } = await show(plugin, `/c/${BOB}`, { settings: false });
        await press(find("huddle-start"));
        await say(() => rtc.devices({ microphone: "not-allowed" }));
        expect([control("mute")!.disabled, reasonOf(control("mute")), find("huddle-settings")]).toEqual([true, "Microphone is off for Chat", null]);
    });

    it("says how the connection stands: being made, one person lost for now, the person's own network gone", async () => {
        const plugin = talking();
        const { rtc, call } = await three(plugin);
        // Somebody whose connection is being made again is drawn so, and nothing is said to arrive from them.
        await say(() => rtc.person(call, "bob", { link: "connecting", speaking: true }));
        expect([seat("bob")!.dataset.state, seat("bob")!.dataset.speaking]).toEqual(["connecting", "0"]);
        await say(() => rtc.person(call, "bob", { link: "on" }));
        await say(() => rtc.person(call, "carol", { link: "lost", speaking: true }));
        expect(seats()).toEqual([["bob", "on"], ["carol", "lost"], ["alice", "on"]]);
        expect([text(find("seat-lost", seat("carol")!)), seat("carol")!.dataset.speaking, find("seat-lost", seat("bob")!), seat("bob")!.dataset.speaking]).toEqual(["Reconnecting…", "0", null, "1"]);
        // They are back: as before.
        await say(() => rtc.person(call, "carol", { link: "on" }));
        expect([seat("carol")!.dataset.state, find("seat-lost"), seat("carol")!.dataset.speaking]).toEqual(["on", null, "1"]);
        // The person's own network is gone: said once for the huddle, nobody is reached, and Leave still works.
        await say(() => rtc.mine(call, { offline: true }));
        expect([panel()!.dataset.offline, text(find("huddle-said"))]).toEqual(["1", "No connection"]);
        expect(seats()).toEqual([["bob", "lost"], ["carol", "lost"], ["alice", "lost"]]);
        expect(all("seat-lost").map((it) => it.closest<HTMLElement>("[data-account]")!.dataset.account)).toEqual(["bob", "carol"]);
        expect(control("leave")!.disabled).toBe(false);
        await say(() => rtc.mine(call, { offline: false }));
        expect([panel()!.dataset.offline, find("huddle-said")]).toEqual(["0", null]);
        expect(seats()).toEqual([["bob", "on"], ["carol", "on"], ["alice", "on"]]);
    });

    it("goes on while another screen is looked at: the small bar with Mute and Leave, and a press on it leads back", async () => {
        const plugin = talking();
        const { pressed, call } = await three(plugin);
        // (In its own conversation it is drawn in full, and not a second time.)
        expect(mini()).toBeNull();
        await press(row(1));
        expect(find("conversation")!.dataset.conv).toBe(BOB);
        expect(panel()).toBeNull();
        const bar = mini()!;
        expect([bar.dataset.state, bar.dataset.call, text(bar.querySelector(".huddle-mini-words")), faces(bar)]).toEqual(["active", call, "Garden", ["bob", "carol"]]);
        expect([!!control("mute", bar), !!control("leave", bar), control("camera", bar), control("screen", bar)]).toEqual([true, true, null, null]);
        await press(control("mute", bar));
        expect(pressed.at(-1)).toBe("muted true");
        // No second huddle is begun meanwhile: the head's control is held back, and names the bar as why.
        const start = find<HTMLButtonElement>("huddle-start")!;
        expect([start.disabled, start.getAttribute("aria-describedby")]).toEqual([true, bar.id]);
        expect(reasonOf(start)).toContain("Garden");
        await press(start);
        expect(plugin.made("call_start")).toEqual([]);
        // The call's sound was handed over once and is kept through the change of screen.
        expect(pressed.filter((p) => p === `attach ${call}` || p === `detach ${call}`)).toEqual([`attach ${call}`]);
        await press(find("huddle-back", bar));
        expect(find("conversation")!.dataset.conv).toBe(GARDEN);
        expect(mini()).toBeNull();
        expect([panel()!.dataset.state, control("mute")!.getAttribute("aria-pressed")]).toEqual(["active", "true"]);
        // The conversation's sheet is another screen too.
        await press(find("open-info"));
        expect(mini()!.dataset.call).toBe(call);
        // Left from the bar: it is gone, with nothing said of the end.
        await press(control("leave", mini()!));
        expect(plugin.made("call_hangup")).toEqual([{ call }]);
        expect(mini()).toBeNull();
    });

    it("is answered from any screen: the small bar rings with Join and Decline, and Join of another huddle waits", async () => {
        const plugin = talking();
        const { rtc } = await show(plugin);
        let call = "";
        await say(() => void (call = plugin.rings(1)));
        const bar = mini()!;
        expect([bar.dataset.state, text(bar.querySelector(".huddle-mini-words")), faces(bar)]).toEqual(["ringing-in", "Incoming huddle Bobby", ["bob"]]);
        expect([control("mute", bar), control("leave", bar)]).toEqual([null, null]);
        await press(control("join", bar));
        expect(plugin.made("call_accept")).toEqual([{ call }]);
        await say(() => plugin.connected(call));
        expect(mini()!.dataset.state).toBe("active");
        // A group's huddle is on meanwhile: its Join is held back, and names the bar of the call the person is in.
        await say(() => plugin.huddleOn(3, ["carol"]));
        await press(row(3));
        const join = control("join", find("huddle-on")!)!;
        expect([join.disabled, join.getAttribute("aria-describedby")]).toEqual([true, mini()!.id]);
        // The bar's own Mute is held back where the microphone cannot be used, and the bar says why in place of the call's state.
        expect(find("huddle-mini-said")).toBeNull();
        await say(() => rtc.devices({ microphone: "refused" }));
        const mute = control("mute", mini()!)!;
        expect([mute.disabled, reasonOf(mute), text(find("huddle-mini-said"))]).toEqual([true, "This browser blocked the microphone", "This browser blocked the microphone"]);
        // (Said once: the bar has no list of reasons beside that.)
        expect(all("huddle-why")).toEqual([]);
    });

    it("is declined from the small bar; and the bar says that it rings, and an end that has a reason until it is dismissed", async () => {
        const plugin = talking();
        await show(plugin);
        let call = "";
        await say(() => void (call = plugin.rings(1)));
        await press(control("decline", mini()!));
        expect([plugin.made("call_decline"), plugin.made("call_hangup"), mini()]).toEqual([[{ call }], [], null]);
        // The person rings Bob and reads another conversation meanwhile.
        await press(row(1));
        await press(find("huddle-start"));
        await press(row(2));
        expect([mini()!.dataset.state, text(find("huddle-mini-said"))]).toEqual(["ringing-out", "Ringing…"]);
        await say(() => plugin.declined(callOf(plugin)));
        expect([mini()!.dataset.state, text(mini()!.querySelector(".huddle-mini-words")), text(find("huddle-mini-said"))]).toEqual(["ended", "Huddle ended Bobby", "declined"]);
        await press(find("huddle-dismiss", mini()!));
        expect(mini()).toBeNull();
    });

    it("draws nothing of an end the person pressed themselves, whatever the plugin says is why", async () => {
        const plugin = talking();
        plugin.ownEnd = "hung up";
        await show(plugin, `/c/${BOB}`);
        await press(find("huddle-start"));
        const call = callOf(plugin);
        await press(control("leave"));
        expect([plugin.made("call_hangup"), panel(), mini()]).toEqual([[{ call }], null, null]);
        let rung = "";
        await say(() => void (rung = plugin.rings(1)));
        await press(control("decline"));
        expect([plugin.made("call_decline"), panel(), mini()]).toEqual([[{ call: rung }], null, null]);
    });

    it("lets an end that is said go by itself, six seconds later", async () => {
        const plugin = talking();
        await show(plugin, `/c/${BOB}`);
        await press(find("huddle-start"));
        const timers = vi.spyOn(globalThis, "setTimeout");
        await say(() => plugin.declined(callOf(plugin)));
        expect(panel()!.dataset.state).toBe("ended");
        const later = timers.mock.calls.filter(([, ms]) => ms === 6000).map(([run]) => run as () => void);
        timers.mockRestore();
        expect(later).toHaveLength(1);
        await say(() => later[0]());
        expect(panel()).toBeNull();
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

    it("draws no bar of its own: the one bar is Home's", async () => {
        await show(talking());
        expect(find("own-header")).toBeNull();
        expect(document.querySelector("header")).toBeNull();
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

// ------------------------------------------- a person whose name is hashed

/**
 * THE OTHER ACCOUNT'S NUMBER IS A HASH OF ITS NAME: the number's own text is `#` and thirteen letters, and that is
 * what the plugin keeps as the title of a conversation of two nobody named. Where the account itself comes by its
 * spelling, the two texts differ and are one account: the conversation is titled by the account, once, by the name
 * the row has for it, and the number's text is nowhere drawn as words somebody gave.
 */
describe.each(NAMES)("a person whose name is hashed, signed in with a %s name", (_kind, user) => {
    const person = hashedName("zo");
    const number = worded(person);

    it("titles the accepted conversation with them by the account alone, in the list", async () => {
        expect(number).toMatch(/^#[a-z0-9]{13}$/);
        const plugin = new FakePlugin(user).ready().dm(4, person, { title: number });
        plugin.say(4, person, "hi", NOON - 200);
        plugin.say(4, plugin.me, "hello", NOON - 100, { state: "read" });
        await show(plugin);
        const title = row(4)!.querySelector(".row-title");
        expect(accountsIn(title)).toEqual([person]);
        expect(text(title)).toBe(`@${person}`);
        expect(text(row(4))).not.toContain(number);
        expect(text(row(4))).toContain("You: hello");
    });

    it("says who asks to write once, in a request's row", async () => {
        const plugin = new FakePlugin(user).ready().dm(9, person, { title: number, request: true });
        plugin.say(9, person, "hello, I found your account", NOON - 500);
        await show(plugin);
        const request = find("request-row")!;
        expect(accountsIn(request)).toEqual([person]);
        expect(text(request.querySelector(".row-title"))).toBe(`@${person}`);
        expect(text(request)).not.toContain(number);
    });

    it("heads the open conversation with them by the account, once", async () => {
        const plugin = new FakePlugin(user).ready().dm(4, person, { title: number });
        plugin.say(4, person, "hi", NOON - 200);
        await show(plugin, `/c/${hex16(4)}`);
        expect(text(find("conv-title"))).toBe(`@${person}`);
        expect(accountsIn(document.querySelector(".conv-head"))).toEqual([person]);
        expect(text(document.querySelector(".conv-head"))).not.toContain(number);
    });

    it("keeps a name somebody gave them as words, with the account beside it where the row says who it is, also a name that begins with the mark of a number", async () => {
        const other = hashedName("yu");
        const plugin = new FakePlugin(user).ready().dm(4, person, { title: "#1 friend" }).dm(9, other, { title: "#2 friend", request: true });
        plugin.say(4, person, "hi", NOON - 200);
        plugin.say(9, other, "hello", NOON - 100);
        await show(plugin, `/c/${hex16(4)}`);
        expect(text(row(4)!.querySelector(".row-title"))).toBe("#1 friend");
        expect(accountsIn(row(4)!.querySelector(".row-title"))).toEqual([]);
        expect(text(find("request-row")!.querySelector(".title-words"))).toBe("#2 friend");
        expect(accountsIn(find("request-row"))).toEqual([other]);
        expect(text(find("conv-title"))).toBe("#1 friend");
        expect(accountsIn(document.querySelector(".conv-head"))).toEqual([person]);
    });
});

// ---------------------------------------------------------- the chat key

describe("the account's chat key", () => {
    it("is not made, saved or published by opening the page, at whatever address: that takes the one press", async () => {
        const plugin = new FakePlugin("alice").contact("bob");
        const { vault } = await show(plugin, `/c/${hex16(1)}`, { setup: false });
        expect(text(find("gate-setup"))).toContain("Set up Chat");
        // (What Chat is for, in the page's one word for a call: a huddle.)
        expect(text(find("gate-setup")!.querySelector("p"))).toBe("Private messages and huddles with the people you know. Only you and the people you write to can read what you send.");
        expect(Array.from(find("gate-setup")!.querySelectorAll("button")).map((b) => text(b))).toEqual(["Set up Chat"]);
        // However long the page is open and whatever the plugin says meanwhile.
        await say(() => {
            plugin.pending = 1;
            plugin.knocked = ["bob"];
            plugin.told();
        });
        expect(find("gate-setup")).toBeTruthy();
        const acted = ["settings_write", "unlock", "publish_keys", "sync", "mark_read"];
        expect(plugin.calls.map((c) => c.method).filter((m) => acted.includes(m))).toEqual([]);
        expect(vault.sealed).toBe(0);
        expect(plugin.file).toBeNull();
        expect(plugin.chainSeed).toBeNull();
        // The press: made, saved, handed over, published.
        await press(button("Set up Chat"));
        expect(plugin.calls.map((c) => c.method).filter((m) => ["settings_write", "unlock", "publish_keys"].includes(m))).toEqual(["settings_write", "unlock", "publish_keys"]);
        expect(plugin.chainSeed).toBe(plugin.made("unlock")[0].seed);
        expect(find("gate-setup")).toBeNull();
        expect(find("list")).toBeTruthy();
    });

    it("is made, saved sealed to the account's file, handed to the plugin and published, the first time", async () => {
        const plugin = new FakePlugin("alice").contact("bob");
        const { vault } = await show(plugin);
        const unlocked = plugin.made("unlock");
        expect(unlocked).toHaveLength(1);
        const seed = unlocked[0].seed as string;
        expect(seed).toMatch(/^[0-9a-f]{64}$/);
        expect(seed).not.toBe("00".repeat(32));
        // The file: what the vault sealed, of a document that holds the seed. Written BEFORE the plugin was given it.
        expect(vault.sealed).toBe(1);
        expect(plugin.file!.startsWith("5e")).toBe(true);
        const document_ = JSON.parse(new TextDecoder().decode(Uint8Array.from(plugin.file!.slice(2).match(/../g)!, (h) => parseInt(h, 16))));
        expect(document_.values).toEqual({ seed });
        const order = plugin.calls.map((c) => c.method).filter((m) => ["settings_read", "make_seed_needed", "settings_write", "unlock", "publish_keys"].includes(m));
        // (Looked for twice: when the page opened, which made nothing, and at the press of "Set up Chat".)
        expect(order).toEqual(["settings_read", "make_seed_needed", "settings_read", "make_seed_needed", "settings_write", "unlock", "publish_keys"]);
        expect(plugin.chainSeed).toBe(seed);
        expect(find("list")).toBeTruthy();
        // Nothing of it is kept in the browser's own stores.
        expect(JSON.stringify({ ...localStorage })).not.toContain(seed);
        expect(localStorage.length).toBe(0);
        expect(sessionStorage.length).toBe(0);
    });

    it("is opened from the file on another device, and nothing is published again", async () => {
        const first = new FakePlugin("alice");
        await show(first);
        const seed = first.made("unlock")[0].seed as string;
        await act(async () => root.unmount());
        // Another device: the same file and chain, a plugin that has no seed yet.
        const second = new FakePlugin("alice");
        second.file = first.file;
        second.chainSeed = first.chainSeed;
        second.keyVersion = first.keyVersion;
        const { vault } = await show(second);
        expect(second.made("unlock")).toEqual([{ seed }]);
        expect(second.made("publish_keys")).toEqual([]);
        expect(second.made("settings_write")).toEqual([]);
        expect(vault.opened).toBe(1);
        expect(find("list")).toBeTruthy();
    });

    it("asks nothing of the vault when the plugin already has the key (a reload)", async () => {
        const plugin = alice();
        const { vault } = await show(plugin);
        expect(plugin.made("unlock")).toEqual([]);
        expect(plugin.made("settings_read")).toEqual([]);
        expect(vault.opened + vault.sealed).toBe(0);
        expect(find("list")).toBeTruthy();
    });

    it("says so when the vault is locked, makes no key, and goes on when it is unlocked", async () => {
        const first = new FakePlugin("alice");
        await show(first);
        await act(async () => root.unmount());
        const plugin = new FakePlugin("alice");
        plugin.file = first.file;
        plugin.chainSeed = first.chainSeed;
        plugin.keyVersion = 1;
        const vault = new FakeVault();
        vault.locked = true;
        await show(plugin, "/", { vault });
        expect(text(find("gate-locked"))).toContain("Unlock your vault to read your messages");
        expect(accountsIn(find("gate-locked"))).toEqual(["alice"]);
        expect(plugin.made("unlock")).toEqual([]);
        expect(plugin.made("settings_write")).toEqual([]);
        expect(find("list")).toBeNull();
        vault.locked = false;
        await press(button("Try again"));
        expect(plugin.made("unlock")).toHaveLength(1);
        expect(find("list")).toBeTruthy();
    });

    it("looks at the chat key again where all that changed is that the seed is open now (another view of Chat on this device opened it): it no longer says the vault is locked", async () => {
        const first = new FakePlugin("alice");
        await show(first);
        await act(async () => root.unmount());
        // (The account's file is there and the chain has no key of it yet.)
        const plugin = new FakePlugin("alice");
        plugin.file = first.file;
        const vault = new FakeVault();
        vault.locked = true;
        await show(plugin, "/", { vault, setup: false });
        expect(find("gate-locked")).toBeTruthy();
        await say(() => {
            plugin.seed = first.seed;
            plugin.told();
        });
        expect(find("gate-locked")).toBeNull();
        // (Its first key waits for the one press, as on any device: nothing was published for it.)
        expect(find("gate-setup")).toBeTruthy();
        expect(plugin.made("publish_keys")).toEqual([]);
    });

    it("in the dock, where Files' question was put off, says what Files asks and asks again on the one press", async () => {
        // (In the dock the dock shows Files' question over this page and the call waits; "Not now" ends it with the
        // refusal and no hop: there is no page to go to.)
        const plugin = new FakePlugin("alice");
        const call = plugin.call.bind(plugin);
        let allowed = false;
        let asked = 0;
        plugin.call = ((method: string, args: never) =>
            method === "settings_write" && !allowed
                ? (++asked, Promise.reject(new Error("needs-user: ipfs grant-chat: whether chat may keep files for you is yours to decide, in Files")))
                : call(method as "sync", args)) as typeof plugin.call;
        await show(plugin);
        expect(text(find("gate-grant"))).toContain("whether chat may keep files for you is yours to decide, in Files");
        expect(text(find("gate-grant"))).not.toContain("needs-user");
        expect(Array.from(find("gate-grant")!.querySelectorAll("button")).map((b) => text(b))).toEqual(["Ask me again"]);
        expect(plugin.made("unlock")).toEqual([]);
        // Nothing but the person's press asks again: a check that the account's standing starts (here the chain's
        // key row is another version) would put Files' question back over the page the moment they said "Not now"
        // (seen on the scratch chain).
        expect(asked).toBe(1);
        await say(() => {
            plugin.keyVersion = 7;
            plugin.told();
        });
        expect(asked).toBe(1);
        expect(find("gate-grant")).toBeTruthy();
        allowed = true;
        await press(button("Ask me again"));
        expect(plugin.made("unlock")).toHaveLength(1);
        expect(find("list")).toBeTruthy();
    });

    it("makes no key when the vault is locked and there is no file yet: a key that cannot be saved is not used", async () => {
        const plugin = new FakePlugin("alice");
        const vault = new FakeVault();
        vault.locked = true;
        await show(plugin, "/", { vault });
        expect(find("gate-locked")).toBeTruthy();
        expect(plugin.made("unlock")).toEqual([]);
        expect(plugin.made("publish_keys")).toEqual([]);
        expect(plugin.file).toBeNull();
    });

    it("says so when the chain has another key than this device's, and publishes only on the one press", async () => {
        // This device's file holds one seed; the chain has the keys of another.
        const first = new FakePlugin("alice");
        await show(first);
        await act(async () => root.unmount());
        const plugin = new FakePlugin("alice");
        plugin.file = first.file;
        plugin.chainSeed = "ee".repeat(32);
        plugin.keyVersion = 4;
        await show(plugin);
        expect(text(find("gate-mismatch"))).toContain("This device's chat key is not the one published for your account");
        expect(plugin.made("publish_keys")).toEqual([]);
        // The file was read again, once, before saying so.
        expect(plugin.made("settings_read")).toHaveLength(2);
        expect(find("list")).toBeNull();
        const only = Array.from(find("gate-mismatch")!.querySelectorAll("button"));
        expect(only).toHaveLength(1);
        expect(text(only[0])).toBe("Publish this device's key as @alice");
        await press(only[0]);
        expect(plugin.made("publish_keys")).toEqual([{}]);
        expect(plugin.chainSeed).toBe(first.chainSeed);
        expect(find("list")).toBeTruthy();
    });

    it("makes no key when the chain has one and the files have none, until the one press", async () => {
        const plugin = new FakePlugin("alice");
        plugin.chainSeed = "ee".repeat(32);
        plugin.keyVersion = 2;
        const { vault } = await show(plugin);
        expect(text(find("gate-lost"))).toContain("Your account's chat key is not in your files");
        expect(plugin.made("unlock")).toEqual([]);
        expect(plugin.made("settings_write")).toEqual([]);
        expect(vault.sealed).toBe(0);
        const only = Array.from(find("gate-lost")!.querySelectorAll("button"));
        expect(only).toHaveLength(1);
        expect(text(only[0])).toBe("Make a new key and publish it as @alice");
        await press(only[0]);
        expect(plugin.made("settings_write")).toHaveLength(1);
        expect(plugin.made("unlock")).toHaveLength(1);
        expect(plugin.made("publish_keys")).toEqual([{}]);
        expect(plugin.chainSeed).toBe(plugin.made("unlock")[0].seed);
        expect(plugin.keyVersion).toBe(3);
        expect(find("list")).toBeTruthy();
    });

    it("takes the seed that won when another device's key landed first", async () => {
        // The plugin holds a seed this device made; meanwhile another device wrote the file and published.
        const plugin = new FakePlugin("alice");
        plugin.seed = "aa".repeat(32);
        const other = new FakePlugin("alice");
        await show(other);
        await act(async () => root.unmount());
        plugin.file = other.file;
        plugin.chainSeed = other.chainSeed;
        plugin.keyVersion = 1;
        await show(plugin);
        expect(plugin.made("unlock")).toEqual([{ seed: other.chainSeed }]);
        expect(plugin.made("publish_keys")).toEqual([]);
        expect(find("list")).toBeTruthy();
    });

    it("is looked at again when the account stands otherwise without a press: another key is published over this device's, and then this one again", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(find("list")).toBeTruthy();
        const mine = plugin.chainSeed;
        await say(() => {
            plugin.chainSeed = "ee".repeat(32);
            plugin.keyVersion = 2;
            plugin.told();
        });
        expect(find("gate-mismatch")).toBeTruthy();
        expect(find("list")).toBeNull();
        // (The lists are not drawn, and their queries are closed: the account's standing alone is open.)
        expect(plugin.open).toBe(1);
        // (Nothing was published over the other key: that takes the press.)
        expect(plugin.made("publish_keys")).toHaveLength(1);
        await say(() => {
            plugin.chainSeed = mine;
            plugin.keyVersion = 3;
            plugin.told();
        });
        expect(find("gate-mismatch")).toBeNull();
        expect(find("list")).toBeTruthy();
    });

    it("is handed over once more when the plugin was started again, from the new session's standing, and no failure is drawn meanwhile", async () => {
        const plugin = new FakePlugin("alice").contact("bob").dm(1, "bob");
        plugin.say(1, "bob", "lunch?", NOON - 5000);
        await show(plugin);
        expect(rowsOf()).toEqual([hex16(1)]);
        expect(plugin.made("unlock")).toHaveLength(1);
        // (Every failure that is drawn at any moment from here on.)
        const drawn: string[] = [];
        const watcher = new MutationObserver(() => {
            for (const failure of document.querySelectorAll('[data-testid="gate-error"], [role="alert"]')) drawn.push(text(failure));
        });
        watcher.observe(document.body, { childList: true, subtree: true });
        await say(() => plugin.restart());
        watcher.disconnect();
        expect(plugin.made("unlock")).toHaveLength(2);
        expect(rowsOf()).toEqual([hex16(1)]);
        expect(drawn).toEqual([]);
        // (The queries of the session before are over: the account's standing and the two lists are open.)
        expect(plugin.open).toBe(3);
    });

    it("says to sign in when nobody is, with no button of its own (the round is Home's), and asks the plugin nothing", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        expect(text(find("gate-signed-out"))).toContain("Sign in to use Chat");
        expect(button("Sign in")).toBeUndefined();
        expect(find("gate-signed-out")!.querySelector("button")).toBeNull();
        expect(plugin.calls).toEqual([]);
        expect(plugin.asked).toEqual([]);
    });

    it("waits while the plugin is starting", async () => {
        const plugin = new FakePlugin("alice", "starting");
        await show(plugin);
        expect(find("gate-starting")).toBeTruthy();
        expect(plugin.calls).toEqual([]);
        expect(plugin.asked).toEqual([]);
    });

    it("says the plugin's words when it does not say how the account stands, and asks anew on Try again", async () => {
        const plugin = alice();
        plugin.ends = "the app's plugin could not be started";
        await show(plugin);
        expect(text(find("gate-error"))).toContain("the app's plugin could not be started");
        expect(find("list")).toBeNull();
        plugin.ends = "";
        await press(button("Try again"));
        expect(find("gate-error")).toBeNull();
        expect(find("list")).toBeTruthy();
        expect(plugin.asked.filter((asked) => asked.query === "standing")).toHaveLength(2);
    });

    it("an account that has not opened its chat key on this device is told who knocked, and nothing else", async () => {
        const plugin = new FakePlugin("alice");
        plugin.knocked = ["bob"];
        const vault = new FakeVault();
        vault.locked = true;
        await show(plugin, "/", { vault });
        const told = document.querySelector(".knocks");
        expect(text(told)).toContain("bob wants to write to you");
        expect(told?.getAttribute("data-knocks")).toBe("bob");
        expect(find("gate-locked")).toBeTruthy();
        // Somebody else knocks: said by the same open query, and nothing is called for it.
        await say(() => {
            plugin.knocked = ["bob", "carol"];
            plugin.told();
        });
        expect(document.querySelector(".knocks")?.getAttribute("data-knocks")).toBe("bob carol");
        expect(plugin.asked).toEqual([{ query: "standing" }]);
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

// THE SEED THAT IS OPEN ON THE DEVICE IS ANOTHER ACCOUNT'S than the one signed in (issue 2828): the plugin fails
// every method that answers or changes what is held with `locked`, and its queries say what a device with no open
// seed says. The page stands as the account's standing says; what it asked the plugin on its own meanwhile, and was
// refused, is nobody's failure to read.
describe("the seed that is open is another account's", () => {
    it("takes the plugin's `locked` quietly wherever the page asks it something without a press: the waiting work, that a conversation was opened and read, that the person types and stopped", async () => {
        narrow = true;
        const plugin = talking();
        plugin.pending = 1;
        for (const method of ["sync", "opened", "mark_read", "typing"]) plugin.refuses.set(method, "locked");
        await show(plugin);
        await say(() => plugin.emit("sync_wanted", {}));
        await press(row(1));
        await type(composer(), "h");
        await type(composer(), "");
        await press(find("back"));
        expect(await left()).toEqual([]);
        // (Each was asked, and refused.)
        expect(plugin.made("sync")).toHaveLength(2);
        expect(plugin.made("opened")).toEqual([{ conv: hex16(1) }]);
        expect(plugin.made("mark_read")).toEqual([{ conv: hex16(1) }]);
        expect(plugin.made("typing")).toEqual([{ conv: hex16(1), on: true }, { conv: hex16(1), on: false }]);
        // (Nothing of it is drawn: the list is there, and no failure is said.)
        expect(find("list")).toBeTruthy();
        expect(document.querySelector('[role="alert"]')).toBeNull();
    });

    it("stands as the plugin says the account stands: this account's seed is read from its file and handed over, and no failure is drawn on the way", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(find("list")).toBeTruthy();
        const own = plugin.seed;
        const handed = plugin.made("unlock").length;
        await say(() => {
            plugin.anothers = true;
            plugin.told();
        });
        expect(plugin.made("unlock").slice(handed)).toEqual([{ seed: own }]);
        expect(plugin.anothers).toBe(false);
        expect(find("list")).toBeTruthy();
        expect(document.querySelector('[role="alert"]')).toBeNull();
        expect(await left()).toEqual([]);
    });

    it("says that the vault is locked where this account's seed cannot be read, as on a device that never opened it; and never an error", async () => {
        const plugin = new FakePlugin("alice");
        const { vault } = await show(plugin);
        const handed = plugin.made("unlock").length;
        vault.locked = true;
        await say(() => {
            plugin.anothers = true;
            plugin.told();
        });
        expect(find("gate-locked")).toBeTruthy();
        expect(find("gate-error")).toBeNull();
        expect(find("list")).toBeNull();
        expect(plugin.made("unlock")).toHaveLength(handed);
        expect(await left()).toEqual([]);
    });
});

// ------------------------------------------------ what cannot be drawn

/**
 * The largest time the plugin's u64 can say, 2^64-1. The reader hands it as a bigint and ../reads-live.ts hands on the
 * number of it (the fake plugin stands behind that): no date can be made of it.
 */
const NO_DATE = Number(2n ** 64n - 1n);

describe("what somebody else wrote and cannot be drawn", () => {
    /** The rows of the open thread, in order: a day by its name, a line by what it says. */
    const thread = () => Array.from(document.querySelectorAll(".thread > li"), (li) => (li.matches('[data-testid="day"]') ? `day: ${text(li)}` : text(li.querySelector(".text") ?? li)));
    /** The rows of a list, in order: a row by its conversation, one that is not drawn by its words. */
    const listed = (id: string) => Array.from(find(id)!.querySelectorAll("li"), (li) => li.querySelector<HTMLElement>("[data-conv]")?.dataset.conv ?? li.getAttribute("data-conv") ?? text(li));
    const ring = (state: string, more: Partial<CallLine> = {}): CallLine => ({ call: hex16(0xc1), conv: hex16(1), from: "bob", video: false, state: state as CallLine["state"], reason: "", verified: false, peers: [{ account: "bob", cid: "c1", verified: false }], ...more });

    it("shows no time for a line whose time is no date, gives it no day of its own, and leaves it where the plugin put it", async () => {
        const plugin = alice().dm(1, "bob");
        const first = plugin.say(1, "bob", "before everything", NO_DATE);
        plugin.say(1, "bob", "are you there?", NOON - DAY);
        const lost = plugin.say(1, "bob", "at no time", NO_DATE);
        plugin.say(1, "bob", "", NO_DATE, { kind: "missed", note: "voice" });
        plugin.say(1, "bob", "still yesterday", NOON - DAY + 60_000);
        plugin.say(1, "bob", "lunch?", NOON - 5000);
        const last = plugin.say(1, "bob", "at one", NOON - 4000);
        await show(plugin, `/c/${hex16(1)}`);
        expect(thread()).toEqual(["before everything", "day: Yesterday", "are you there?", "at no time", "Missed huddle from @bob", "still yesterday", "day: Today", "lunch?", "at one"]);
        // No time is drawn for the three; the others have theirs.
        expect([bubble(first.id), bubble(lost.id), find("system-line")].map((line) => line!.querySelector("time"))).toEqual([null, null, null]);
        expect(text(bubble(last.id)!.querySelector("time"))).toMatch(/^\d\d:\d\d$/);
        expect(text(find("conversation"))).not.toMatch(/Invalid Date|NaN/);
    });

    it("shows no time in the list for a conversation whose last line's time is no date", async () => {
        const plugin = talking();
        plugin.say(2, "carol", "from the end of time", NO_DATE);
        await show(plugin);
        expect([text(row(2)!.querySelector(".row-last")), text(row(2)!.querySelector("time"))]).toEqual(["from the end of time", ""]);
        expect(text(row(1)!.querySelector("time"))).toMatch(/^\d\d:\d\d$/);
    });

    it("says no size of a file whose size is none", async () => {
        const plugin = talking();
        const file = (index: number, size: number) => ({ index, name: `file-${index}.pdf`, mime: "application/pdf", size });
        plugin.say(1, "bob", "three files", NOON - 3000, { attachments: [file(0, -5), file(1, NaN), file(2, 812)] });
        await show(plugin, `/c/${hex16(1)}`);
        expect(all("attachment-file").map((chip) => [text(chip.querySelector(".file-name")), chip.querySelector("small.muted")?.textContent ?? null])).toEqual([
            ["file-0.pdf", null],
            ["file-1.pdf", null],
            ["file-2.pdf", "812 B"],
        ]);
    });

    it("says of a message that cannot be drawn that it cannot be shown, and every other row stays", async () => {
        const plugin = talking();
        // (What a line holds is the plugin's to type. One that is not so: reactions that are no list, and a group's line about nobody.)
        const odd = plugin.say(1, "bob", "with reactions that are no list", NOON - 3000, { reactions: null as never });
        plugin.say(1, "bob", null as never, NOON - 2500, { kind: "group", note: "added" });
        plugin.say(1, "bob", "and one after them", NOON - 2000);
        await show(plugin, `/c/${hex16(1)}`);
        expect(thread()).toEqual(["day: Yesterday", "are you there?", "yes", "day: Today", "lunch?", "at one", "This message cannot be shown.", "This message cannot be shown.", "and one after them"]);
        expect([find("broken"), !!composer(), rowsOf()]).toEqual([null, true, [hex16(1), hex16(3), hex16(2)]]);
        // The plugin says the line again, whole: it is drawn.
        await say(() => {
            odd.reactions = [];
            plugin.told();
        });
        expect(thread().slice(-3)).toEqual(["with reactions that are no list", "This message cannot be shown.", "and one after them"]);
    });

    it("says of a conversation and of a request that cannot be drawn that they cannot be shown, and every other row stays", async () => {
        const plugin = talking().dm(8, "erin", { request: true }).dm(9, "frank", { request: true });
        plugin.say(8, "erin", "hello?", NOON - 1000);
        // (A request whose last line is no text, and a group whose name is none.)
        plugin.say(9, "frank", { no: "text" } as never, NOON - 900);
        plugin.conv(hex16(3)).title = null as never;
        await show(plugin);
        expect([listed("requests"), listed("conversations")]).toEqual([
            ["This request cannot be shown.", hex16(8)],
            [hex16(1), "This conversation cannot be shown.", hex16(2)],
        ]);
        expect(find("broken")).toBeNull();
    });

    it("does not draw a call whose state it has no words for, and draws it once it has", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        for (const state of ["on-hold", "constructor", ""]) {
            await say(() => plugin.emit("call", ring(state)));
            expect([state, all("huddle").length, all("huddle-mini").length, all("unshown").length, find("broken"), !!find("conversation")]).toEqual([state, 0, 0, 0, null, true]);
        }
        // And on another screen, where a call is drawn small: the same.
        await go("/");
        await say(() => plugin.emit("call", ring("on-hold")));
        expect([all("huddle-mini").length, all("unshown").length, find("broken")]).toEqual([0, 0, null]);
        await go(`/c/${hex16(1)}`);
        await say(() => plugin.emit("call", ring("active")));
        expect(find("huddle")!.dataset.state).toBe("active");
    });

    it("says of a call that cannot be drawn that it cannot be shown, and the rest of the page stays", async () => {
        const plugin = talking();
        await show(plugin, `/c/${hex16(1)}`);
        await say(() => plugin.emit("call", ring("ringing-in", { peers: undefined as never })));
        expect([all("unshown").map((it) => text(it)), all("huddle").length, find("broken"), !!find("conversation"), rowsOf().length]).toEqual([["This huddle cannot be shown."], 0, null, true, 3]);
        // The plugin says it again, whole: it is drawn.
        await say(() => plugin.emit("call", ring("ringing-in")));
        expect([all("unshown").length, find("huddle")?.dataset.state]).toEqual([0, "ringing-in"]);
        // And where it is drawn small, on another screen: the same.
        await go("/");
        await say(() => plugin.emit("call", ring("ringing-in", { peers: undefined as never })));
        expect([all("unshown").map((it) => text(it)), all("huddle-mini").length, find("broken"), rowsOf().length]).toEqual([["This huddle cannot be shown."], 0, null, 3]);
        await say(() => plugin.emit("call", ring("ringing-in")));
        expect([all("unshown").length, find("huddle-mini")?.dataset.state]).toEqual([0, "ringing-in"]);
    });

    it("says that something went wrong where what throws is no row: in the pane that threw, with the list beside it and the way back", async () => {
        const plugin = talking();
        // (A group whose name is none: its row cannot be drawn, and neither can the head of its conversation.)
        plugin.conv(hex16(3)).title = null as never;
        await show(plugin, `/c/${hex16(3)}`);
        const broken = find("broken", find("pane-main")!)!;
        expect([text(broken.querySelector('[role="alert"]')), text(broken.querySelector("a"))]).toEqual(["Something went wrong.", "Back to Chats"]);
        expect(rowsOf()).toEqual([hex16(1), hex16(2)]);
        await press(broken.querySelector("a"));
        expect([find("broken"), !!find("nothing")]).toEqual([null, true]);
        await press(row(1));
        expect(find("conversation")!.dataset.conv).toBe(hex16(1));
    });

    it("and where the whole page cannot be drawn: in its own words, never on the router's screen", async () => {
        /** A plugin whose list holds a row that is none: nothing a row's own frame could catch. */
        class Odd extends FakePlugin {
            list(_which: ListName, _first: number, _after: Place | null, tell: (now: Live<ListPage>) => void) {
                tell({ data: { rows: [null as never], more: false, next: null }, error: undefined, pending: false, followed: true });
                return () => undefined;
            }
        }
        await show(new Odd("alice").ready());
        expect([text(find("broken")?.querySelector('[role="alert"]') ?? null), find("shell")]).toEqual(["Something went wrong.", null]);
        expect(text()).not.toContain("Unexpected Application Error");
    });
});

describe.each(NAMES)("a huddle, signed in with a %s name", (_kind, user) => {
    it("has the others and one seat of the person's own, whose account the plugin names by its number", async () => {
        const plugin = new FakePlugin(user).ready().dm(1, "bob");
        await show(plugin);
        const told = { call: hex16(0xc1), conv: hex16(1), from: plugin.me, video: false, state: "active" as const, reason: "", verified: false, peers: [{ account: plugin.me, cid: "c0", verified: false }, { account: "bob", cid: "c1", verified: false }] };
        await say(() => plugin.emit("call", told));
        // The small bar: the faces of the others, never the person's own.
        expect(Array.from(find("huddle-mini")!.querySelectorAll<HTMLElement>("[data-face]"), (face) => face.dataset.face)).toEqual(["bob"]);
        // In its conversation: bob, and the person once, as "You".
        await go(`/c/${hex16(1)}`);
        expect(all("huddle-person").map((seat) => [seat.dataset.account, seat.dataset.me, text(seat.querySelector(".huddle-name"))])).toEqual([
            ["bob", "0", "@bob"],
            [user, "1", "You"],
        ]);
    });
});
