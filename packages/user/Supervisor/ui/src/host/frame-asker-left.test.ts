// THE STANDING NOTE THAT THE DOCK WAS LEFT (../left-list.ts `noteAskerLeft`; gofractally/psibase#3405), AT THE
// SUPERVISOR'S FRAME: where the frame drops it (frame.ts `enter`), what a sign-out that runs beside an entry leaves of
// it, and THE WHOLE ROUND it is there for: the installed app ended and started again, where the storage the frame
// under the dock's page saw is gone and only the cookies stand. AND THAT ROUND WHERE THE FRAME NEVER ENTERS
// (gofractally/psibase#3452): the person logged in again by their own press and the tab left the dock, or the browser
// ended, before the frame under the dock's page had entered. The note is then dropped at the person's doing, by the
// sign-in pages' one door for a choice (../sign-in/person-chose.ts), which is real here over the real dropper.
//
// WHAT IS REAL HERE: the frame (frame.ts `createClientPluginHost`, a page's `open` and its `enter`), the sign-out
// (./sign-out.ts `signOutOf`) over the frames' own wiring (./sign-out-frame.ts), the lists (../left-list.ts), the
// sign-in pages' record and mark (../sign-in/device.ts `rememberChoice`, ../signed-mark.ts) and the signed-in page
// itself (../sign-in/probe.ts, a page's script: loaded, it answers).
// WHAT IS STOOD IN: the host a page is attached to (it counts the pages that reached it); the key store's record of
// who an app is entered as (what a test says, as in frame-take-up.test.ts); the key store's and the vault's part of a
// sign-out; the browser's cookies (ONE jar, as a browser has one for this host) and its two storages (the sign-in
// pages' own and the one the frame under the dock's page sees, of which this document's storage is one at a time).
// The rule of whose note an entry drops: entered-as.test.ts. When the sign-out says the note: sign-out.test.ts.
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

/** The pages that reached a host made IN THE FRAME: a page is attached to its host as the last thing of its entry (frame.ts `enter`). */
const inFrame = vi.hoisted(() => ({ attached: 0 }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach() {
            ++inFrame.attached;
        }
        detach() {}
        call() {}
        notBelow() {}
        end() {}
    },
}));
// WHO EACH APP IS ENTERED AS is the key store's record: here what a test says of the app, and nobody otherwise.
// `closed`: the record cannot be read here, and the device's record answers (./entered-as.ts).
const sealed = { users: new Map<string, string>(), closed: false };
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async (app: string) => (sealed.closed ? { ok: false, why: "not readable in this test" } : { ok: true, session: { user: sealed.users.get(app) ?? null, accounts: [] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const at = (app: string) => `https://${app}.${NETWORK}`;
const MINE = at("supervisor");
const HOME = at("home");
const RECORD = "psibase.accounts.v1";
/** The record a sign-up leaves: the account listed, current, and named for the dock. */
const SIGNED_UP = JSON.stringify({ current: "alice", accounts: [{ name: "alice" }], apps: { home: "alice" } });
const happy = (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;
const parent = Object.getOwnPropertyDescriptor(window, "parent");
const top = Object.getOwnPropertyDescriptor(window, "top");
const above = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");
/** This window as it was found: no window above it. */
const asFound = () => {
    if (parent) Object.defineProperty(window, "parent", parent);
    else delete (window as unknown as { parent?: unknown }).parent;
    if (top) Object.defineProperty(window, "top", top);
    else delete (window as unknown as { top?: unknown }).top;
    if (above) Object.defineProperty(window.location, "ancestorOrigins", above);
    else delete (window.location as unknown as { ancestorOrigins?: unknown }).ancestorOrigins;
};

/** A test's limit: a page's first entry loads the host's code, and the signed-in page is loaded anew each time. */
const LIMIT = 30_000;
/** Waits until `there()`: a page's first entry loads the host's code, which is more than a turn. Ends by itself where it never is; says whether it was. */
const until = async (there: () => boolean) => {
    for (let i = 0; i < 2000 && !there(); ++i) await new Promise((turn) => setTimeout(turn, 5));
    return there();
};

/** THE BROWSER'S COOKIES FOR THIS HOST, one jar: each line's name and value; a name written with `Max-Age=0` is removed. */
const jar = new Map<string, string>();

/**
 * THE TWO STORAGES of a browser that keeps a framed origin's storage apart: the sign-in pages' own (`pages`), and the
 * one the frame under the dock's page sees (`frame`). This document's storage is made to be one of them at a time.
 */
const kept = { pages: new Map<string, string>(), frame: new Map<string, string>() };
let here: keyof typeof kept = "frame";
const be = (where: keyof typeof kept) => {
    const now = new Map<string, string>();
    for (let i = 0; i < window.localStorage.length; ++i) {
        const name = window.localStorage.key(i)!;
        now.set(name, window.localStorage.getItem(name)!);
    }
    kept[here] = now;
    window.localStorage.clear();
    for (const [name, value] of kept[where]) window.localStorage.setItem(name, value);
    here = where;
};

/** The workers this browser made for the frame, and what the frame posted to each. */
const workers: { posted: { t?: string }[] }[] = [];
/** A browser that gives a person's tabs one host, in a worker. `lock`: what asking for a lock does; a frame's host starts once its lock is held (frame.ts `shared`). */
const browser = (lock: (held: () => Promise<void>) => unknown) => {
    vi.stubGlobal(
        "SharedWorker",
        class {
            port: object;
            constructor() {
                const made = { posted: [] as { t?: string }[] };
                workers.push(made);
                this.port = { start() {}, close() {}, addEventListener() {}, postMessage: (message: { t?: string }) => void made.posted.push(message) };
            }
        },
    );
    Object.defineProperty(navigator, "locks", { configurable: true, value: { request: (_name: string, held: () => Promise<void>) => lock(held) } });
};

let create: (typeof import("./frame"))["createClientPluginHost"];
let list: typeof import("../left-list");
let device: typeof import("../sign-in/device");
let mark: typeof import("../signed-mark");
let signOutOf: (typeof import("./sign-out"))["signOutOf"];
let frameDoors: (typeof import("./sign-out-frame"))["frameDoors"];
let personChoseBy: (typeof import("../sign-in/person-chose"))["personChoseBy"];
beforeAll(async () => {
    happy.setURL(`${MINE}/host.html`);
    // (This document's origin, as a browser has it: the frame reads the network from it.)
    Object.defineProperty(window, "origin", { configurable: true, value: MINE });
    Object.defineProperty(document, "cookie", {
        configurable: true,
        get: () => [...jar].map(([name, value]) => `${name}=${value}`).join("; "),
        set: (line: string) => {
            const [pair, ...attributes] = line.split("; ");
            const cut = pair.indexOf("=");
            if (attributes.includes("Max-Age=0")) jar.delete(pair.slice(0, cut));
            else jar.set(pair.slice(0, cut), pair.slice(cut + 1));
        },
    });
    // (Loaded once the address is this host's: the lists and the mark read it as they load.)
    ({ createClientPluginHost: create } = await import("./frame"));
    list = await import("../left-list");
    device = await import("../sign-in/device");
    mark = await import("../signed-mark");
    ({ signOutOf } = await import("./sign-out"));
    ({ frameDoors } = await import("./sign-out-frame"));
    ({ personChoseBy } = await import("../sign-in/person-chose"));
    for (const line of ["debug", "warn", "error"] as const) vi.spyOn(console, line).mockImplementation(() => undefined);
});
afterAll(() => {
    delete (document as unknown as { cookie?: string }).cookie;
});
afterEach(() => {
    vi.unstubAllGlobals();
    Reflect.deleteProperty(navigator, "locks");
    asFound();
    sealed.users.clear();
    sealed.closed = false;
    jar.clear();
    window.localStorage.clear();
    kept.pages.clear();
    kept.frame.clear();
    here = "frame";
    inFrame.attached = 0;
    workers.length = 0;
});

/** One start of the supervisor's frame, in the browser as it stands. `?host=frame`: a host in the frame for anybody, the suites' way. */
const start = (search = "?host=frame") => {
    happy.setURL(`${MINE}/host.html${search}`);
    return create({ identity: async (_origin: string, user: string) => ({ user, token: `a token of ${user}` }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee"));
};
type Frame = ReturnType<typeof start>;
let channels = 0;
/** A page of `app` opens a channel of its own at `frame`: no view named, so it is that app's own page (./shell.ts). */
const open = (frame: Frame, app: string) =>
    frame.handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: `c${++channels}`, action: "open" }, origin: at(app), source: { postMessage: () => undefined } } as unknown as MessageEvent);
/** The same, and its entry is over: the page reached a host in the frame. */
const opened = async (frame: Frame, app: string) => {
    const before = inFrame.attached;
    open(frame, app);
    if (!(await until(() => inFrame.attached > before))) throw new Error(`the page of ${app} was not attached to a host`);
};

/**
 * THE DOCK'S "SIGN OUT", WHOLE, as the frame under the dock's page does it. The key store's part ends the dock's
 * session and answers who it was; `vault`: what happens while the vault's frame is asked, which then says it is done.
 */
const signOut = (vault: () => Promise<void> = async () => undefined) =>
    signOutOf(
        HOME,
        frameDoors(
            async () => {
                const was = sealed.users.get("home");
                sealed.users.delete("home");
                return was;
            },
            async () => undefined,
            async (request) => {
                await vault();
                return { ok: true, value: { dropped: 0, ...(request.account ? { forgot: request.account } : {}) } };
            },
        ),
        MINE,
    );

describe("the standing note that the dock was left, where a page is entered at the supervisor's frame (frame.ts `enter`)", () => {
    it("THE DOCK'S OWN PAGE IS ENTERED AS AN ACCOUNT: the note is dropped", async () => {
        list.noteAskerLeft("home");
        sealed.users.set("home", "alice");
        await opened(start(), "home");
        expect(list.askerLeft("home")).toBe(false);
    }, LIMIT);

    it("the dock's own page is entered as NOBODY: the note stands", async () => {
        list.noteAskerLeft("home");
        await opened(start(), "home");
        expect(list.askerLeft("home")).toBe(true);
    }, LIMIT);

    it("AN APP'S OWN PAGE is entered as an account, at its own address: the dock's note stands", async () => {
        list.noteAskerLeft("home");
        sealed.users.set("chat", "alice");
        await opened(start(), "chat");
        expect(list.askerLeft("home")).toBe(true);
    }, LIMIT);
});

// AN ENTRY AND A SIGN-OUT SIDE BY SIDE. The dock opens channels when it needs them, also while its "Sign out" runs. An
// entry reads who the dock is entered as and then waits (its host starts); the sign-out ends the session, waits (the
// vault's frame), writes the record and says the note. Neither order may leave the dock noted as entered.
describe("the standing note, where an entry and the dock's sign-out run side by side", () => {
    it("AN ENTRY WHOSE HOST'S START IS HELD WHILE THE SIGN-OUT RUNS WHOLE DOES NOT COST THE NOTE: what it read before the start drops nothing after it", async () => {
        let release = (): void => undefined;
        const gate = new Promise<void>((given) => (release = given));
        browser((held) => gate.then(held));
        sealed.users.set("home", "alice");
        const frame = start("");
        open(frame, "home");
        // (The worker was asked for: the entry has read who the dock is entered as, and its host's start waits for the lock.)
        if (!(await until(() => workers.length > 0))) throw new Error("the entry did not reach its host's start");
        await signOut();
        release();
        if (!(await until(() => workers.some((worker) => worker.posted.some((message) => message.t === "attach"))))) throw new Error("the entry did not end");
        expect(list.askerLeft("home")).toBe(true);
    }, LIMIT);

    it("AN ENTRY THAT LANDS AFTER THE SESSION'S END AND BEFORE THE RECORD IS WRITTEN (the vault's frame is being asked; the key store's record cannot be read here, and the record still names the account) DOES NOT COST IT EITHER: the note is said after the record's write", async () => {
        sealed.users.set("home", "alice");
        sealed.closed = true;
        window.localStorage.setItem(RECORD, SIGNED_UP);
        const frame = start();
        await signOut(() => opened(frame, "home"));
        expect(list.askerLeft("home")).toBe(true);
    }, LIMIT);
});

// THE WHOLE ROUND, as the installed app plays it (issue 3405's three plays, in one browser). The frame under the dock's
// page is kept apart from the sign-in pages; this browser is marked as signed in since the sign-up; and at each start
// of the app the storage that frame saw is NEW: no record of its own, and no key store's record. The dock's page,
// told nobody, frames the signed-in page and asks.
describe("the installed app ended and started again: what the signed-in page then answers the dock", () => {
    /**
     * The signed-in page, loaded once in a frame under the dock's page. Answers what it posted, and to which origin.
     * (A load of its own each time, by an address of its own: the script runs again, over the same lists and mark.
     * No module is loaded anew under the frame, whose own loading may still be under way.)
     */
    let loads = 0;
    const probe = async () => {
        const posted: { to: string; data: unknown }[] = [];
        const page = { postMessage: (data: unknown, to: string) => void posted.push({ to, data }) };
        Object.defineProperty(window, "parent", { configurable: true, value: page });
        Object.defineProperty(window, "top", { configurable: true, value: page });
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [HOME] });
        happy.setURL(`${MINE}/signed-in.html`);
        try {
            await import(/* @vite-ignore */ `../sign-in/probe?load=${++loads}`);
        } finally {
            asFound();
        }
        return posted;
    };
    const says = (signedIn: boolean) => [{ to: HOME, data: { type: "PSIBASE_SIGNED_IN", signedIn } }];
    /** The app is ended and started again: the storage the frame saw is gone, and the key store's record with it, which is kept there. The cookies stand. Answers the new start's frame. */
    const startedAgain = () => {
        be("frame");
        window.localStorage.clear();
        sealed.users.clear();
        return start();
    };
    /**
     * THE PERSON IS IN THE DOCK AGAIN, by a round of the sign-in page: that page records the choice IN ITS OWN STORAGE
     * (../sign-in/device.ts `rememberChoice`) and nothing in the frame's; the sign-in is taken up under the dock's page
     * (the key store there names the account), and the dock's own page is entered.
     */
    const backIn = async (frame: Frame) => {
        be("pages");
        device.rememberChoice("home", "alice");
        be("frame");
        sealed.users.set("home", "alice");
        await opened(frame, "home");
    };

    it("\"Sign out\", ended, started: NO, the dock was left. \"Sign in\", ended, started with no sign-out: YES. The second \"Sign out\", in a frame whose storage holds no record, ended, started: NO", async () => {
        // (As a sign-up left it: the pages' record and their mark; and, under the dock, the record of the arrival and the key store's.)
        be("pages");
        window.localStorage.setItem(RECORD, SIGNED_UP);
        mark.markSigned(true);
        be("frame");
        window.localStorage.setItem(RECORD, SIGNED_UP);
        sealed.users.set("home", "alice");

        await signOut();
        let frame = startedAgain();
        expect(await probe()).toEqual(says(false));

        await backIn(frame);
        frame = startedAgain();
        expect(await probe()).toEqual(says(true));

        // (The quiet round that yes sends the dock through brings the account back in to it, as a sign-in does.)
        await backIn(frame);
        await signOut();
        startedAgain();
        expect(await probe()).toEqual(says(false));
    }, 2 * LIMIT);

    // gofractally/psibase#3452. THE FRAME UNDER THE DOCK'S PAGE NEVER ENTERS in the three below: the dock's page names
    // the account from the node's word before that frame has entered, and the tab left the dock, or the browser ended,
    // in that moment. Nothing here opens a channel at a frame after the sign-out.
    /** As a sign-up left this browser (the pages' record and their mark; under the dock, the record of the arrival and the key store's), and then the dock's "Sign out". */
    const signedUpThenOut = async () => {
        be("pages");
        window.localStorage.setItem(RECORD, SIGNED_UP);
        mark.markSigned(true);
        be("frame");
        window.localStorage.setItem(RECORD, SIGNED_UP);
        sealed.users.set("home", "alice");
        await signOut();
    };
    /**
     * A LOG-IN ON THE SIGN-IN PAGE, as that page ends every one (../sign-in/main.ts `signIn`): in its own storage the
     * account is no longer one that was signed out, and it is the choice for `app`. AND, ONLY WHERE THE PERSON PRESSED
     * FOR IT, the page's one door for a choice: the real one (../sign-in/person-chose.ts) with the real rule, over the
     * real dropper; the vault's telling is stood in. (That the page asks the door only for a press is its own line, and
     * no test of this file holds it.)
     */
    const loggedIn = async (app: string, pressed: boolean) => {
        be("pages");
        device.markSignedOut("alice", false);
        device.rememberChoice(app, "alice");
        if (pressed) await personChoseBy({ drop: list.forgetAskerLeft, tell: async () => undefined, quiet: () => false })(app, "alice");
        be("frame");
    };

    it("\"Sign out\"; A LOG-IN THE PERSON PRESSED FOR on the sign-in page; the frame under the dock's page never enters; ended, started: YES. The note was dropped at the person's doing", async () => {
        await signedUpThenOut();
        await loggedIn("home", true);
        startedAgain();
        // RED BEFORE THE MEND: NO. The note stood over somebody who had logged in, and the dock showed "Welcome back" with one press, "Sign in as alice".
        // FAULT (the door hands the rule "not the person's own doing"): red here.
        expect(await probe()).toEqual(says(true));
    }, LIMIT);

    it("the same with A LOG-IN NOBODY PRESSED FOR (the page asked for the passkey by itself): NO still. Such a log-in does not pass the door, and nothing else of it drops the note: the frame's drop is the only one for that road", async () => {
        await signedUpThenOut();
        await loggedIn("home", false);
        startedAgain();
        // FAULT (the note dropped without the rule, where every log-in takes the account's own sign-out note back: ../left-list.ts `forgetSignedOut`): red here.
        expect(await probe()).toEqual(says(false));
    }, LIMIT);

    it("the same pressed log-in INTO ANOTHER APP: the dock's answer is NO still", async () => {
        await signedUpThenOut();
        await loggedIn("chat", true);
        startedAgain();
        // FAULT (the rule does not ask the app): red here.
        expect(await probe()).toEqual(says(false));
    }, LIMIT);
});
