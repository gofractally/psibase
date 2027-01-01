// WHAT THE CHANNEL OF A FRAME THAT SHOWS ONE STORED ACTION MAY ASK, AT THE SUPERVISOR'S FRAME (frame.ts `shows`).
// The dock names such a channel `show/<ticket>` for a frame it puts up at another app's asking: it is no page of its
// app. It is served by a table of its own: its close, a call, a live query and its stop, and the network's name. The
// vault's door and the person's log are a page's, and are answered refused there by the frame itself; everything else
// a page's channel asks is answered nothing. Each case has the same request on a page of the same app that the dock
// carries beside it: there it is served, so what is held of the show's channel is not held of nothing.
// (The host here is a stand-in that records what it was handed; the vault's door and the sign-out are spies.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";

/** What a host was handed, and whose host it was (the account it was made for; `on`: that host's number, where it is kept). */
type Handed = { channel: Channel; user: string; on?: number; id?: number; reads?: unknown };
const host = vi.hoisted(() => ({
    /** Each host that was made: whose, its number, and its word that the node refused the account's token (the shared host's side then asks the frames for another: remote.ts). */
    made: [] as { user: string; session: number; refused(): boolean }[],
    attached: [] as unknown[],
    /** THE TICKETS A HOST REFUSES AT ATTACH, as host.ts does one that was said on another host: the channel is attached nowhere and is told that its session ended. */
    refuses: new Set<bigint>(),
    /** While true: the frame's own making of a host fails ("no room"). */
    noRoom: false,
    detached: [] as unknown[],
    calls: [] as unknown[],
    lives: [] as unknown[],
    stops: [] as unknown[],
    names: [] as unknown[],
    proceeds: [] as unknown[],
    undecideds: [] as unknown[],
    fronts: [] as unknown[],
}));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
// (The frame's link to a host is the real one, but for a host that cannot be made while a case says so.)
vi.mock("./remote", async (original) => {
    const real = await original<typeof import("./remote")>();
    return {
        ...real,
        remoteHost: (...given: Parameters<typeof real.remoteHost>) => {
            if (host.noRoom) throw new Error("no room");
            return real.remoteHost(...given);
        },
    };
});
vi.mock("./host", async (original) => {
    const { SESSION_ENDED, tellSessionEnded } = await import("./host-number");
    return {
        ...(await original<typeof import("./host")>()),
        ClientHost: class {
            user: string;
            session: number;
            /** The channels that show and are attached here. One that is not is answered that its session ended, as host.ts answers it (host-show-channel.test.ts holds that). */
            shows = new Set<Channel>();
            constructor(deps: { user: string; session: number; refused(): boolean }) {
                this.user = deps.user;
                this.session = deps.session;
                host.made.push({ user: deps.user, session: deps.session, refused: deps.refused });
            }
            attach(channel: Channel) {
                if (channel.ticket !== undefined && host.refuses.has(channel.ticket)) return tellSessionEnded(channel);
                if (channel.ticket !== undefined) this.shows.add(channel);
                host.attached.push({ channel, user: this.user, on: this.session });
            }
            detach(channel: Channel) {
                host.detached.push({ channel, user: this.user });
            }
            call(channel: Channel, id: number, _method: string, _args: string, _beside?: unknown, reads?: unknown) {
                host.calls.push({ channel, user: this.user, id, reads });
                if (channel.ticket !== undefined && !this.shows.has(channel)) channel.send({ kind: "reply", id, ok: false, source: "host", code: "session-ended", message: SESSION_ENDED });
            }
            live(channel: Channel, id: number, _query: Uint8Array, reads?: unknown) {
                host.lives.push({ channel, user: this.user, id, reads });
                if (channel.ticket !== undefined && !this.shows.has(channel)) channel.send({ kind: "live-end", id, message: SESSION_ENDED });
            }
            liveStop(channel: Channel, id: number) {
                host.stops.push({ channel, user: this.user, id });
            }
            networkName(channel: Channel, id: number) {
                host.names.push({ channel, user: this.user, id });
            }
            proceed(channel: Channel) {
                host.proceeds.push({ channel, user: this.user });
            }
            undecided(channel: Channel) {
                host.undecideds.push({ channel, user: this.user });
            }
            pageFront(channel: Channel) {
                host.fronts.push({ channel, user: this.user });
            }
            notBelow() {}
            settled() {
                return Promise.resolve();
            }
            end() {}
        },
    };
});
// WHO IS SIGNED IN is the key store's record: here the dock, and every app, is entered as `who.user` (alice, until a
// case has another account in front), with `who.accounts` connected.
const who = vi.hoisted(() => ({ user: "alice", accounts: ["alice"] }));
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async () => ({ ok: true, session: { user: who.user, accounts: [...who.accounts] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
/** (Where a case runs on the test's clock, a turn is 20 ms of that clock.) */
const turns = (): Promise<unknown> => (vi.isFakeTimers() ? vi.advanceTimersByTimeAsync(20) : new Promise((r) => setTimeout(r, 20)));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 100 && !there(); ++i) await turns();
    expect(there()).toBe(true);
};
/** What of `list` the host was handed on the channel that shows under `ticket`. */
const shown = (list: unknown[], ticket: bigint) => (list as Handed[]).filter((h) => h.channel.ticket === ticket);
/** What of `list` the host was handed on a page's channel of `app`. */
const paged = (list: unknown[], app: string) => (list as Handed[]).filter((h) => h.channel.app === app && h.channel.page === true);

/** What the frame posted to the dock's top window (this frame's parent and top: here, the test's own window). */
const toDock: { message: any; to: string }[] = [];
const kinds = (channel: string) => toDock.filter((g) => g.message.channel === channel && g.message.payload).map((g) => g.message.payload);
/** The vault's door, as the frame asks it: it answers what it sealed or opened. */
const door = vi.fn(async (op: "ks/seal" | "ks/open", _account: string, _app: string, _name: string, _data: string) => ({ ok: true, value: op === "ks/seal" ? { sealed: "00" } : { data: "00" } }));
const signOut = vi.fn(async () => true);
/** THE KEY STORE'S TOKEN for whoever is entered: what it is now, how often it was asked for, and (`hold`) what its next answers wait for. */
const token = { now: "t", asked: 0, hold: undefined as Promise<void> | undefined };
let handle: (event: MessageEvent) => void;
/** Every page of `app`'s origin has its session read again, and follows what is read (frame.ts `reread`). */
let reread: (app: string) => Promise<boolean>;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    vi.spyOn(window, "postMessage").mockImplementation(((message: unknown, to: string) => void toDock.push({ message, to })) as never);
    const { createClientPluginHost } = await import("./frame");
    // (The key store has a token for whoever is entered: that account's host is started with what it answers.)
    const identity = async (_origin: string, user: string) => {
        ++token.asked;
        await token.hold;
        return { user, token: token.now };
    };
    const frame = createClientPluginHost({ identity, submit: async () => ({ block: 0, floor: 0 }), seal: door, signOut }, Promise.resolve("c0ffee"));
    [handle, reread] = [frame.handle, frame.reread];
});
beforeEach(() => {
    toDock.length = 0;
    door.mockClear();
    signOut.mockClear();
});

/** A message from the dock's top page. */
const dock = (channel: string, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: DOCK, source: window } as unknown as MessageEvent);
/** The dock carries a page of `app` on `channel`, and that page is on its host (a request of the page's is decided for the host's account only then). */
const carries = async (app: string, channel: string) => {
    dock(channel, { action: "open", view: app });
    let on = false;
    for (let i = 0; i < 100 && !on; ++i) {
        dock(channel, { action: "seal", id: 901 + i, name: "settings", data: "00", as: "nobody" });
        await turns();
        on = kinds(channel).some((p) => p.kind === "seal" && p.id === 901 + i && /not signed in as that account/.test(p.message));
    }
    toDock.length = 0;
};
/** The number the dock says for the host a ticket was said on (the stand-in host compares none: host-show-channel.test.ts holds that). */
const SESSION = 31;
/** The dock names the channel of a frame that shows a stored action of `app` under `ticket`, and it is on its host. */
const shows = async (app: string, ticket: bigint) => {
    dock(`show/${ticket}`, { action: "open", view: app, session: SESSION });
    await until(() => shown(host.attached, ticket).length > 0);
    return `show/${ticket}`;
};
const REFUSED = (action: string, app: string) => `client host: \`${action}\` on a channel that shows a stored action of ${app}: refused (such a channel asks a call, a live query and the network's name)`;

// THE WINDOW COMES TO THE FRONT (frame.ts, `visibilitychange`): the frame names ONE of its pages to each host they are
// on, the first it has there. (This case stands first: here the page that was opened before the channel that shows
// has closed, so that channel is the first this frame has on its host.)
describe("the window comes to the front, in a frame whose first channel on a host shows one stored action", () => {
    it("the host is told for the page the dock carries, not for the channel that shows: that one is nobody's moment, and named in the page's place it would leave the host's pages without theirs", async () => {
        await carries("chat", "chat:0:main");
        await shows("shop", 6n);
        await carries("shop", "shop:0:main");
        dock("chat:0:main", { action: "close" });
        await until(() => paged(host.detached, "chat").length > 0);
        Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "visible" });
        document.dispatchEvent(new Event("visibilitychange"));
        await until(() => host.fronts.length > 0);
        expect((host.fronts as Handed[]).map((front) => ({ app: front.channel.app, page: front.channel.page, ticket: front.channel.ticket }))).toEqual([{ app: "shop", page: true, ticket: undefined }]);
    });
});

describe("the vault's door and the person's log, on a channel that shows one stored action", () => {
    it("`seal`, `unseal` and `signed` are each answered refused by the frame itself, with or without a press, and the vault is not asked; on a page of the same app that the dock carries the vault is asked", async () => {
        const PAGE = "shop:1:main";
        await carries("shop", PAGE);
        const SHOWS = await shows("shop", 7n);
        const sealed = (channel: string, id: number) => {
            dock(channel, { action: "seal", id, name: "settings", data: "00", as: "alice" });
            dock(channel, { action: "unseal", id: id + 1, name: "settings", data: "00", as: "alice" });
        };
        sealed(PAGE, 10);
        sealed(SHOWS, 20);
        dock(SHOWS, { action: "signed", id: 22, as: "alice" });
        dock(SHOWS, { action: "signed", id: 23, as: "alice", ask: true });
        // (The page's next two are carried to the door: the four before them, on the channel that shows, were not.)
        sealed(PAGE, 30);
        await until(() => [10, 11, 30, 31].every((id) => kinds(PAGE).some((p) => p.id === id)));
        const no = { ok: false, code: "refused", message: "this page is not that app's" };
        expect(kinds(SHOWS)).toEqual([
            { kind: "seal", id: 20, ...no },
            { kind: "seal", id: 21, ...no },
            { kind: "signed", id: 22, ...no },
            { kind: "signed", id: 23, ...no },
        ]);
        expect(door.mock.calls.map((call) => call.slice(0, 3))).toEqual([
            ["ks/seal", "alice", "shop"],
            ["ks/open", "alice", "shop"],
            ["ks/seal", "alice", "shop"],
            ["ks/open", "alice", "shop"],
        ]);
    });
});

describe("what a channel that shows one stored action asks", () => {
    it("a call, a live query and its stop, and the network's name reach its host on the ticket's channel, with no word of the frame's about reading", async () => {
        const SHOWS = await shows("shop", 8n);
        dock(SHOWS, { action: "call", id: 41, method: "m", args: "{}" });
        dock(SHOWS, { action: "live", id: 42, query: new Uint8Array([1, 2]) });
        dock(SHOWS, { action: "live-stop", id: 42 });
        dock(SHOWS, { action: "network-name", id: 43 });
        const lists = [host.calls, host.lives, host.stops, host.names];
        await until(() => lists.every((list) => shown(list, 8n).length > 0));
        expect(lists.map((list) => shown(list, 8n).map((h) => ({ app: h.channel.app, page: h.channel.page, id: h.id, reads: h.reads })))).toEqual([
            [{ app: "shop", page: undefined, id: 41, reads: undefined }],
            [{ app: "shop", page: undefined, id: 42, reads: undefined }],
            [{ app: "shop", page: undefined, id: 42, reads: undefined }],
            [{ app: "shop", page: undefined, id: 43, reads: undefined }],
        ]);
    });

    it("nothing else: who is signed in, a sign-out, a hop, a closed approval and the dock's own asks are answered nothing, reach no host and no sign-out, and the console says so; each is served on a page the dock carries", async () => {
        const PAGE = "shop:2:main";
        await carries("shop", PAGE);
        const SHOWS = await shows("shop", 9n);
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            const roles = { as: "alice", account: "team", actions: [] };
            const asked: { action: string; id?: number }[] = [
                { action: "session", id: 1 },
                { action: "accounts", id: 2 },
                { action: "sign-out", id: 3 },
                { action: "switch-intent", id: 4, ...{ account: "bob", n: "n1" } },
                { action: "intro-ticket", id: 5, ...{ as: "alice" } },
                { action: "key-rows", id: 6, ...{ as: "alice", press: false } },
                { action: "roles-use", id: 7, ...{ as: "alice" } },
                { action: "roles-wrap", id: 8, ...roles },
                { action: "roles-send", id: 9, ...roles },
                { action: "roles-render", id: 10, ...roles },
                { action: "roles-working", id: 11, ...roles },
                { action: "user-preferences", id: 12 },
                { action: "proceed", ...{ hop: "h1" } },
                { action: "undecided", ...{ app: "shop", request: "r1" } },
            ];
            for (const one of asked) dock(SHOWS, one);
            // (The same on the page's channel, after them: each that is answered there is answered, and the two that are
            // the host's reach it. What was posted before them on the channel that shows has been looked at by then.
            // A page the dock carries is answered nothing for `user-preferences`: the dock's hello says them.)
            for (const one of asked) dock(PAGE, one.id === undefined ? one : { ...one, id: one.id + 100 });
            const answered = asked.flatMap((one) => (one.id !== undefined && one.action !== "user-preferences" ? [one.id + 100] : []));
            await until(() => answered.every((id) => kinds(PAGE).some((p) => p.id === id)) && paged(host.proceeds, "shop").length > 0 && paged(host.undecideds, "shop").length > 0);
            expect(kinds(SHOWS)).toEqual([]);
            expect([shown(host.proceeds, 9n), shown(host.undecideds, 9n)]).toEqual([[], []]);
            expect(signOut).toHaveBeenCalledTimes(1);
            expect(said.mock.calls.map((c) => c[0])).toEqual(asked.map((one) => REFUSED(one.action, "shop")));
        } finally {
            said.mockRestore();
        }
    });

    it("its close: the host is told the channel is gone, and a call on it afterwards reaches no host", async () => {
        const PAGE = "shop:3:main";
        await carries("shop", PAGE);
        const SHOWS = await shows("shop", 10n);
        dock(SHOWS, { action: "close" });
        dock(SHOWS, { action: "call", id: 51, method: "m", args: "{}" });
        // (The page's call, made after it, is handed over: the one before it was not.)
        dock(PAGE, { action: "call", id: 52, method: "m", args: "{}" });
        await until(() => paged(host.calls, "shop").some((c) => c.id === 52));
        expect([shown(host.detached, 10n).length, shown(host.calls, 10n)]).toEqual([1, []]);
    });
});

// A TICKET'S NUMBER IS ONE HOST'S (host.ts `Channel.session`), so a channel that shows is on the host it was opened
// on and on no other: where a page of the dock follows a change of who is in front to that account's host, a channel
// that shows ENDS. (These cases change who is in front for every channel this file has opened: they stand last.)
describe("a channel that shows one stored action, when what the key store says of its origin changes", () => {
    it("another list of accounts for the same account: a page the dock carries is told to ask its session again, and the channel that shows is told nothing", async () => {
        const PAGE = "shop:4:main";
        await carries("shop", PAGE);
        const SHOWS = await shows("shop", 11n);
        who.accounts = ["alice", "zed"];
        await reread("home");
        expect([kinds(PAGE), kinds(SHOWS)]).toEqual([[{ kind: "session-changed" }], []]);
    });

    it("another account in front: it leaves its host and is entered on NONE; it is told once that its session ended, not again when the next event is read, and a call, a live query and the network's name on it are answered so by the frame and reach no host; a page the dock carries is on the new account's host", async () => {
        const PAGE = "shop:5:main";
        await carries("shop", PAGE);
        const SHOWS = await shows("shop", 12n);
        const pagesBefore = paged(host.attached, "shop").filter((a) => a.user === "alice").length;
        // (The writer changes the two records a step apart: TWO events, each one more fresh read. First who is entered, then the accounts.)
        [who.user, who.accounts] = ["bob", ["alice"]];
        await reread("home");
        // (Every page the dock carries here is on bob's host by then; what a channel that shows was handed is looked at after that.)
        await until(() => paged(host.attached, "shop").filter((a) => a.user === "bob").length === pagesBefore);
        who.accounts = ["bob"];
        await reread("home");
        const ended = { kind: "state", state: { status: "stale", reason: "the session ended", user: "", service: "shop", session: 0 } };
        // (The second event was read: the page is told to ask its session again. The channel that shows was told at the first, and nothing at the second.)
        expect([shown(host.attached, 12n).map((a) => a.user), shown(host.detached, 12n).map((a) => a.user), kinds(SHOWS), kinds(PAGE).at(-1)]).toEqual([["alice"], ["alice"], [ended], { kind: "session-changed" }]);
        dock(SHOWS, { action: "call", id: 61, method: "m", args: "{}" });
        dock(SHOWS, { action: "live", id: 62, query: new Uint8Array([1, 2]) });
        dock(SHOWS, { action: "live-stop", id: 62 });
        dock(SHOWS, { action: "network-name", id: 63 });
        // (The page's call, made after them, is handed to bob's host: the four before it were looked at by then.)
        dock(PAGE, { action: "call", id: 64, method: "m", args: "{}" });
        await until(() => paged(host.calls, "shop").some((c) => c.id === 64 && c.user === "bob"));
        expect([kinds(SHOWS).slice(1), [host.calls, host.lives, host.stops, host.names].map((list) => shown(list, 12n))]).toEqual([
            [
                { kind: "reply", id: 61, ok: false, source: "host", code: "session-ended", message: "the session ended" },
                { kind: "live-end", id: 62, message: "the session ended" },
                { kind: "network-name", id: 63, ok: false, message: "the session ended" },
            ],
            [[], [], [], []],
        ]);
    });
});

// THE NUMBER OF A HOST THAT RUNS IN THE FRAME ITSELF (./host-number.ts; frame.ts `local`), as the worker's host has
// it (worker.test.ts). The clock stands still here, as it does for two hosts made in one millisecond.
describe("the number of each host the frame makes in itself", () => {
    it("IS NOT THE CLOCK'S: two hosts made in one millisecond have two numbers, each whole and from 1 on, and neither is that millisecond's", async () => {
        const MS = 1_800_000_000_000;
        const clock = vi.spyOn(Date, "now").mockReturnValue(MS);
        try {
            const before = host.made.length;
            for (const user of ["carol", "dave"]) {
                [who.user, who.accounts] = [user, [user]];
                await reread("home");
                await until(() => host.made.some((made) => made.user === user));
            }
            const numbers = host.made.slice(before).map((made) => made.session);
            expect(numbers.map((n) => Number.isSafeInteger(n) && n > 0)).toEqual([true, true]);
            expect(new Set([...numbers, MS]).size).toBe(3);
        } finally {
            clock.mockRestore();
        }
    });
});

// ONCE A CHANNEL THAT SHOWS WAS TOLD THAT ITS SESSION ENDED, ITS WINDOW IS POSTED NOTHING MORE BUT THE ANSWER TO AN ASK
// (frame.ts `showDoor`). Three tell such a channel so: its host at attach (its ticket was said on another host), the
// shared host's side (the channel was here when a host was made again) and this frame (another account in front).
// What each sends passes one door on its way to the window, and the rule is held there, once.
// (The shared host's side is the real one, in the frame: remote.ts. Its waits run on the test's clock in these cases,
// and nothing sleeps. The host is the stand-in: it refuses a ticket at attach where a case says so, and refuses what a
// channel it did not attach asks, as host.ts does.)
describe("a channel that shows one stored action, once it was told that its session ended", () => {
    const onTestClock = () => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    const ended = { kind: "state", state: { status: "stale", reason: "the session ended", user: "", service: "shop", session: 0 } };
    /** EVERYTHING a channel's window was posted, in turn: a state by its reason, anything else by its kind. */
    const said = (channel: string) => kinds(channel).map((p) => (p.kind === "state" ? p.state.reason.replace(/^(signed-out): .*/, "$1") : p.kind));
    /** `user` is in front: every page this frame has follows to that account's host, a new one, whose wait for its first token is then over. */
    const inFront = async (user: string) => {
        [who.user, who.accounts] = [user, [user]];
        await reread("home");
        await until(() => host.made.some((made) => made.user === user));
        await vi.advanceTimersByTimeAsync(3000);
    };
    /**
     * THE SESSION ON `user`'S HOST IS OVER, AND SOMEBODY SIGNS IN AGAIN: the node refuses the token and the key store
     * has no other, so after its wait the shared host's side ends the session and tells every channel; then the key
     * store has another token, a page opens (its name is answered), the frames are asked for the token once more, and
     * a host is made again. `meanwhile`: what a case has asked while that last asking is under way.
     */
    const overAndInAgain = async (user: string, PAGE: string, meanwhile?: () => void) => {
        const made = () => host.made.filter((one) => one.user === user);
        const signedOut = () => said(PAGE).filter((reason) => reason === "signed-out").length;
        const [hosts, told] = [made().length, signedOut()];
        // (Past the time within which the frames are not asked a second time.)
        await vi.advanceTimersByTimeAsync(5000);
        made()[hosts - 1].refused();
        await vi.advanceTimersByTimeAsync(3000);
        await until(() => signedOut() > told);
        let release!: () => void;
        [token.now, token.hold] = [`${token.now}+`, new Promise<void>((resolve) => (release = resolve))];
        const asked = token.asked;
        const next = `shop:${user}-${hosts}:main`;
        dock(next, { action: "open", view: "shop" });
        await until(() => token.asked > asked);
        meanwhile?.();
        await turns();
        token.hold = undefined;
        release();
        await until(() => made().length > hosts && (host.attached as Handed[]).some((a) => a.on === made()[hosts].session && a.channel.page === true));
        return next;
    };

    it("ITS HOST REFUSED IT AT ATTACH (its ticket was said on another host), the session is then over and somebody signs in again: its window got that one state and nothing of what the shared host's side sent it afterwards, `signed-out` at the sign-out and that its session ended once more when a host was made again; what it asks from then on is answered by the frame and reaches no host", async () => {
        onTestClock();
        try {
            await inFront("erin");
            const PAGE = "shop:6:main";
            await carries("shop", PAGE);
            host.refuses.add(13n);
            const SHOWS = "show/13";
            dock(SHOWS, { action: "open", view: "shop", session: SESSION });
            await until(() => kinds(SHOWS).length > 0);
            await overAndInAgain("erin", PAGE);
            expect(kinds(SHOWS)).toEqual([ended]);
            dock(SHOWS, { action: "call", id: 71, method: "m", args: "{}" });
            dock(SHOWS, { action: "live", id: 72, query: new Uint8Array([1, 2]) });
            dock(SHOWS, { action: "network-name", id: 73 });
            // (The page's call, made after them, is handed to the host made last: the three before it were looked at by then.)
            dock(PAGE, { action: "call", id: 74, method: "m", args: "{}" });
            await until(() => paged(host.calls, "shop").some((c) => c.id === 74));
            expect([kinds(SHOWS).slice(1), [host.calls, host.lives, host.names].map((list) => shown(list, 13n))]).toEqual([
                [
                    { kind: "reply", id: 71, ok: false, source: "host", code: "session-ended", message: "the session ended" },
                    { kind: "live-end", id: 72, message: "the session ended" },
                    { kind: "network-name", id: 73, ok: false, message: "the session ended" },
                ],
                [[], [], []],
            ]);
        } finally {
            vi.useRealTimers();
        }
    });

    it("AN ASK THAT WAS ON ITS WAY WHEN THAT STATE PASSED IS STILL ANSWERED, AND NOTHING ELSE PASSES: a call and a live query asked while a host was being made again are refused by that host after the channel was told, and both refusals reach its window; after them an answer about the network's name does too, and an item of the live query, a state and an event do not", async () => {
        onTestClock();
        try {
            await inFront("frank");
            const PAGE = "shop:8:main";
            await carries("shop", PAGE);
            const SHOWS = await shows("shop", 15n);
            const AGAIN = await overAndInAgain("frank", PAGE, () => {
                dock(SHOWS, { action: "call", id: 81, method: "m", args: "{}" });
                dock(SHOWS, { action: "live", id: 82, query: new Uint8Array([1, 2]) });
            });
            // (The page's call, made now, is handed to the host made last: what that host answered the two before it has come by then.)
            dock(PAGE, { action: "call", id: 84, method: "m", args: "{}" });
            await until(() => paged(host.calls, "shop").some((c) => c.id === 84));
            await turns();
            expect([said(SHOWS).slice(0, 2), kinds(SHOWS).slice(2)]).toEqual([
                ["signed-out", "the session ended"],
                [
                    { kind: "reply", id: 81, ok: false, source: "host", code: "session-ended", message: "the session ended" },
                    { kind: "live-end", id: 82, message: "the session ended" },
                ],
            ]);
            // WHOEVER SENDS (here the case, on the channel as the shared host's side has it; then one event on the page
            // that opened last, which has come when the four before it have been looked at).
            const [to, last] = [shown(host.attached, 15n)[0].channel, paged(host.attached, "shop").at(-1)!.channel];
            to.send({ kind: "live", id: 82, block: 1, pending: false, followed: true, answer: new Uint8Array([1]) });
            to.send({ kind: "state", state: { status: "live", reason: "", user: "frank", service: "shop", session: 1 } });
            to.send({ kind: "event", session: 1, name: "changed", json: "null" });
            to.send({ kind: "network-name", id: 83, ok: false, message: "the session ended" });
            last.send({ kind: "event", session: 1, name: "after", json: "null" });
            await until(() => kinds(AGAIN).some((p) => p.kind === "event"));
            expect(kinds(SHOWS).slice(4)).toEqual([{ kind: "network-name", id: 83, ok: false, message: "the session ended" }]);
        } finally {
            vi.useRealTimers();
        }
    });

    it("THE SHARED HOST'S SIDE ENDED IT (it was here when a host was made again): it got `signed-out` with every page, then that its session ended; when the session is over once more and a host is made again it gets neither, while the page beside it is told; and when another account is in front it gets nothing, and the host is told that it left", async () => {
        onTestClock();
        try {
            await inFront("gina");
            const PAGE = "shop:9:main";
            await carries("shop", PAGE);
            const SHOWS = await shows("shop", 14n);
            await overAndInAgain("gina", PAGE);
            expect(said(SHOWS)).toEqual(["signed-out", "the session ended"]);
            await overAndInAgain("gina", PAGE);
            expect([said(SHOWS), said(PAGE)]).toEqual([["signed-out", "the session ended"], ["signed-out", "signed-out"]]);
            await inFront("hana");
            // (Every page the dock carries here is on hana's host by then.)
            await until(() => paged(host.attached, "shop").some((a) => a.user === "hana"));
            await turns();
            expect([said(SHOWS), shown(host.detached, 14n).map((d) => d.user)]).toEqual([["signed-out", "the session ended"], ["gina"]]);
        } finally {
            vi.useRealTimers();
        }
    });

    it("IS NOT TOLD SO BY THE STATE THAT ITS HOST COULD NOT START: the state that says its session ended reaches its window after that one, once; from then on nothing is posted when the session is read again, and what it asks is answered by the frame that its session ended", async () => {
        const SHOWS = "show/16";
        host.noRoom = true;
        try {
            // (An account no page of this frame is on a host of: the channel's own entering is what asks for its host.)
            [who.user, who.accounts] = ["ivan", ["ivan"]];
            dock(SHOWS, { action: "open", view: "shop", session: SESSION });
            await until(() => kinds(SHOWS).length > 0);
        } finally {
            host.noRoom = false;
        }
        // (The session is read again: a channel that shows and is on no host is entered on none, and is told that its session ended.)
        await reread("home");
        expect(said(SHOWS)).toEqual(["the host could not start: no room", "the session ended"]);
        await reread("home");
        dock(SHOWS, { action: "call", id: 91, method: "m", args: "{}" });
        await until(() => kinds(SHOWS).some((p) => p.kind === "reply"));
        expect(kinds(SHOWS).slice(2)).toEqual([{ kind: "reply", id: 91, ok: false, source: "host", code: "session-ended", message: "the session ended" }]);
    });
});
