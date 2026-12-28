// WHAT THE SUPERVISOR'S FRAME GIVES ITS TAKING UP TO LOOK AT (frame.ts `takeUp`), where it is kept apart from the
// sign-in pages (Safari): ITS OWN note of what it took up last, under the name of THE APP OF THE ORIGIN THAT POSTED;
// its own key store's record for that app; the vault's frame beside it, asked for that app; and whether its page is
// shown by the dock. Whether nothing is then left to take up is ./entered-as.ts `nothingLeft` (entered-as.test.ts);
// here: that the frame asks with the right things, and that the legacy path is left out, or asked, for a real page.
// (gofractally/psibase#2810. The host is a stand-in, as in frame-sign-out.test.ts.)
//
// EACH TEST ENDS ONLY WHEN THE FRAME HAS ENTERED EVERY PAGE THE TEST LOADED. The frame answers a page's `session`
// (what `load` resolves with) from the taking up and one read of the key store. THE ENTERING of the page (frame.ts
// `enter`) runs beside that and ends later: the page's host is started, which loads two modules; and where the page
// is entered as an account the document's proofs are made, once, which loads two more and then reads this network's
// address from `window`, and are told of the account (frame.ts `enteredFor`). A test that ends with the answer leaves
// all of that under way, and so does the file: where the modules come after the file's environment is gone, the
// frame reads a `window` that is no more ("window is not defined", once for each entering as an account).
// Nothing is polled and nothing sleeps: THE FRAME'S OWN LAST ACT FOR A PAGE ends the wait (`entered`, `afterEach`):
//   - a page entered as an account: the document's proofs are told of that account. What they are made with is not
//     this test's (frame-signed-proofs.test.ts): they are stood in for here, and no pass is run;
//   - a page entered as nobody: its host is handed the page (`attach`). (An account's host is not made here: the
//     key store of this test has no token for it, and such a host waits for one, on a clock this file holds.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { takenUpKey } from "../signed-mark";

/** THE FRAME'S LAST ACT FOR EACH PAGE IT HAS ENTERED, in order: `proofs <account>`, or `host <app>`. */
const entered = vi.hoisted(() => {
    const acts: string[] = [];
    let wake: () => void = () => undefined;
    return {
        acts,
        act: (what: string) => {
            acts.push(what);
            wake();
        },
        /** Resolves once `what` has come `times` times in all. Each act of the frame wakes it: nothing is polled. */
        came: async (what: string, times: number) => {
            while (acts.filter((act) => act === what).length < times) await new Promise<void>((woken) => (wake = woken));
        },
    };
});

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach(channel: { app: string }) {
            entered.act(`host ${channel.app}`);
        }
        detach() {}
        call() {}
        notBelow() {}
        end() {}
    },
}));
vi.mock("./signed-page", () => ({ documentProofs: () => (account: string | undefined) => entered.act(`proofs ${account}`) }));
// WHO EACH APP IS ENTERED AS is the key store's record: here what a test says of the app, and nobody otherwise.
const sealed = new Map<string, string>();
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async (app: string) => ({ ok: true, session: { user: sealed.get(app) ?? null, accounts: [] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const AT = 1797774710212;
const originOf = (app: string) => `https://${app}.${NETWORK}`;

/** A page's window: what the frame posts to it, and a promise of its answer to a `session` request (no clock: the frame's own message ends the wait). */
const pageWindow = () => {
    const waiting = new Map<number, (payload: any) => void>();
    const window = {
        postMessage: (message: any) => {
            const payload = message?.payload;
            if (payload?.kind === "session") waiting.get(payload.id)?.(payload);
        },
    } as unknown as Window;
    return { window, session: (id: number) => new Promise<any>((answered) => waiting.set(id, answered)) };
};

/** What the legacy path was asked (`Legacy.seed`), and which apps the vault's frame was asked for (`Legacy.held`). */
const legacy: unknown[][] = [];
const vaultAsked: string[] = [];
/** What the vault's frame holds, by app: the account whose keys were placed last, and when. */
const vault = new Map<string, { account: string; at: number }>();
let frame: { handle(event: MessageEvent): void; reread(app: string): Promise<boolean> };
beforeAll(async () => {
    // THE CLOCK IS HELD (`setTimeout` alone), and never moved: a host in the frame that has no token for its account
    // waits three seconds for one (remote.ts) and then tells its pages that the session is over. No test here waits
    // for that; on the machine's clock each such wait would run on after the file.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    frame = createClientPluginHost(
        {
            identity: async () => ({ user: undefined, token: undefined }),
            submit: async () => ({ block: 0, floor: 0 }),
            seed: async (...args: unknown[]) => void legacy.push(args),
            held: async (app: string) => {
                vaultAsked.push(app);
                const has = vault.get(app);
                return has ? { partition: true, accounts: [has.account], at: has.at } : { partition: true, accounts: [], at: 0 };
            },
        },
        Promise.resolve("c0ffee"),
    );
});
// (What the frame left on the held clock goes with the clock: nothing of it is the machine's.)
afterAll(() => void vi.useRealTimers());
/** What the frame owes each page the test loaded: its last act for the page (`entered`). */
const owed: Promise<string>[] = [];
/** How often each act has been owed so far, in this file. */
const due = new Map<string, number>();
afterEach(async () => {
    // THE FRAME HAS ENTERED EVERY PAGE THE TEST LOADED (see the top), before what the frame reads is cleared for the
    // next test, and before the file may end.
    for (const act of await Promise.all(owed.splice(0))) {
        due.set(act, (due.get(act) ?? 0) + 1);
        await entered.came(act, due.get(act)!);
    }
    legacy.length = 0;
    vaultAsked.length = 0;
    vault.clear();
    sealed.clear();
    window.localStorage.clear();
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: undefined });
});

/** A page at `origin` opens its channel and asks who is signed in; resolves with the frame's answer, which it gives only once the taking up is over (and never, to a page it does not answer). */
const loadAt = (origin: string, more: object = {}) => {
    const page = pageWindow();
    const post = (request: object) => frame.handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...request }, origin, source: page.window } as unknown as MessageEvent);
    post({ action: "open" });
    const answer = page.session(1);
    post({ action: "session", id: 1, ...more });
    return answer;
};
/** The same, for a page of `app` at its own address on this network. The frame then owes the page its entering: the test does not end before it. */
const load = (app: string, more: object = {}) => {
    const answer = loadAt(originOf(app), more);
    owed.push(answer.then((said: { user?: string | null }) => (said.user ? `proofs ${said.user}` : `host ${app}`)));
    return answer;
};
/** Everything names `account` for `app`: the key store, the frame's note, the vault's frame. */
const agreed = (app: string, account: string) => {
    sealed.set(app, account);
    vault.set(app, { account, at: AT });
    window.localStorage.setItem(takenUpKey(app), JSON.stringify({ account, at: AT }));
};

describe("a page's load at a frame kept apart (frame.ts `takeUp`)", () => {
    it.each([
        { kind: "readable", app: "tokens", account: "alice" },
        { kind: "hashed", app: "chat", account: "carolaccount1" },
    ])("NOTHING IS LEFT TO TAKE UP ($kind name): the legacy path is not asked; the vault's frame is asked once, for the app of the origin that posted; the page is answered who it is entered as; the note is as it was", async ({ app, account }) => {
        agreed(app, account);
        const note = window.localStorage.getItem(takenUpKey(app));
        // (What the message names is nothing: another app, another account.)
        expect(await load(app, { app: "home", view: "home", user: "bob", account: "bob" })).toMatchObject({ kind: "session", id: 1, user: account });
        expect(legacy).toEqual([]);
        expect(vaultAsked).toEqual([app]);
        expect(window.localStorage.getItem(takenUpKey(app))).toBe(note);
        expect(window.localStorage.length).toBe(1);
    });

    it("THE NOTE IS THE APP'S OWN: one kept under another app's name, for the same account and moment, is not this app's, and the legacy path is asked as before", async () => {
        agreed("files", "alice");
        window.localStorage.removeItem(takenUpKey("files"));
        window.localStorage.setItem(takenUpKey("mail"), JSON.stringify({ account: "alice", at: AT }));
        expect(await load("files")).toMatchObject({ user: "alice" });
        expect(legacy).toEqual([[originOf("files"), false, false]]);
    });

    it("THE VAULT'S FRAME IS ASKED FOR THE APP ITSELF: keys held for another app, for the same account and moment, are not this app's", async () => {
        agreed("fuel", "alice");
        vault.delete("fuel");
        vault.set("mail", { account: "alice", at: AT });
        expect(await load("fuel")).toMatchObject({ user: "alice" });
        expect(vaultAsked).toEqual(["fuel"]);
        expect(legacy).toEqual([[originOf("fuel"), false, false]]);
    });

    it("THE KEY STORE'S RECORD IS THE APP'S OWN: another app entered as the account says nothing of this one", async () => {
        agreed("docs", "alice");
        sealed.delete("docs");
        sealed.set("mail", "alice");
        expect(await load("docs")).toMatchObject({ user: null });
        expect(legacy).toEqual([[originOf("docs"), false, false]]);
        expect(vaultAsked).toEqual([]);
    });

    it("UNDER THE DOCK (the browser lists the app's page and, above it, the dock's) the legacy path is asked though everything agrees: it enters the app as the dock's account itself", async () => {
        agreed("teams", "alice");
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [originOf("teams"), originOf("home")] });
        expect(await load("teams")).toMatchObject({ user: "alice" });
        expect(legacy).toEqual([[originOf("teams"), false, false]]);
        expect(vaultAsked).toEqual([]);
    });

    it("THE APP HAS JUST BEEN ENTERED AS ANOTHER ACCOUNT (`reread`): the legacy path is asked again though everything agrees; the load before it asked nothing of it", async () => {
        agreed("notes", "alice");
        expect(await load("notes")).toMatchObject({ user: "alice" });
        expect(legacy).toEqual([]);
        expect(await frame.reread("notes")).toBe(true);
        expect(legacy).toEqual([[originOf("notes"), true, false]]);
    });

    it("A PAGE THAT IS NOT OF THIS NETWORK, though its address begins with an app's name (another network's, this network's name inside another's, another scheme): nothing is taken up for it and nothing is asked for it, though everything agrees for the app it names; it is never answered", async () => {
        agreed("ledger", "alice");
        const answered: string[] = [];
        for (const foreign of ["https://ledger.evil.example:8443", `https://ledger.${NETWORK}.evil.example`, `http://ledger.${NETWORK}`]) void loadAt(foreign).then(() => answered.push(foreign));
        // (A page of this network, loaded after them, is answered: whatever the frame did for the others it has done by now.)
        agreed("clock", "alice");
        expect(await load("clock")).toMatchObject({ user: "alice" });
        expect(vaultAsked).toEqual(["clock"]);
        expect(legacy).toEqual([]);
        expect(answered).toEqual([]);
    });
});
