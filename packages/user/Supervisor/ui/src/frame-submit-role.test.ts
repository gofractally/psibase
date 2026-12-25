// A CLIENT PLUGIN'S TRANSACTION AT A SUPERVISOR FRAME, WHILE THE DOCK SHOWS A ROLE (gofractally/psibase#2935).
//
// A page of an app the dock shows can open its client-plugin channel at one of ITS OWN supervisor frames (the shared
// library is the page's own code, and a page need not use it). The frame is then under the dock (host/origin.ts
// `underDock`): THERE THE PERSON'S KEY SIGNS FOR THE PAGE'S PLUGIN ONLY ON THE DOCK'S WORD THAT NO ROLE IS IN USE
// (host/roles-submit.ts `frameSubmit`, the one function both frames give the host). A role: nothing is signed, and the
// page is told so. A dock that does not answer in time: nothing is sent either. A page at its own address has no dock
// above it: nobody is asked, nothing is waited for, and its own actions are signed as ever.
//
// WHAT IS REAL HERE: the frames' own entry files, LOADED AS THEY ARE (main.ts, the older frame; host-entry.ts, the
// host-only frame), so that the `submit` under test is the one each file gives the host of client plugins; the
// function they share; and the legacy supervisor with its checks and its door (supervisor.ts `hostSubmit`).
// WHAT IS PLAYED: the host of client plugins (host/frame.ts: a stand-in that keeps what the entry file gave it), the
// plugins of the transaction's machinery (as host-submit.test.ts plays them), the vault's frame, and the windows
// above this frame (the app's page and the dock's page).
import type { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { CLIENT_PLUGIN_REQUEST, FUNCTION_CALL_REQUEST, FUNCTION_CALL_RESPONSE } from "@psibase/common-lib/messaging";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import type { HostTransaction } from "./host/consent";
import { wasSent } from "./host/failure";
import type { Legacy } from "./host/frame";
import { ROLES_ASK, ROLES_ASK_REPLY, ROLES_SUBMIT, ROLES_SUBMIT_REPLY, ROLE_ASK_MS } from "./host/roles-submit";
import { actionsOf, methodNumber, packSignedTransaction, packTransaction, transactionOfSigned } from "./host/transaction";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

// The vault is another origin's frame: what it answers is given here, and what it was asked is kept.
const vault = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));
vi.mock("./vault-locked", () => ({ noteVaultLocked: vi.fn(), noteKeyMissing: vi.fn() }));
vi.mock("./guest-session", async (original) => ({ ...(await original<typeof import("./guest-session")>()), requestSignIn: vi.fn() }));
vi.mock("./host/tables", () => ({ indexedDbBackend: () => () => ({ get: async () => null }) }));
vi.mock("./host/session-reader", () => ({ readSession: async () => ({ ok: true, session: { user: null, accounts: [] }, names: undefined }) }));
vi.mock("./host/token-reader", () => ({ browserEnv: () => ({}), readIdentity: async () => ({ ok: false, why: "not read in this test" }) }));
vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));
// (The frame's own page draws nothing here, and its client key is not this test's.)
vi.mock("./main-page", () => ({ MainPage: () => null }));
vi.mock("./client-key", async (original) => ({ ...(await original<typeof import("./client-key")>()), loadClientKey: async () => undefined }));

// THE HOST OF CLIENT PLUGINS is a stand-in that keeps what the frame's entry file gave it: `given.legacy.submit` is
// that file's own `submit`. And every legacy supervisor an entry file makes is kept, so that its plugins can be played.
const given = vi.hoisted(() => ({ legacy: [] as unknown[], supervisors: [] as unknown[], started: 0, start: undefined as undefined | (() => unknown) }));
vi.mock("./host/frame", () => ({
    createClientPluginHost: (legacy: unknown) => {
        given.legacy.push(legacy);
        return { handle: () => undefined, reread: async () => false, serves: () => [], sawEvent: () => undefined };
    },
}));
vi.mock("./supervisor", async (original) => {
    const real = await original<typeof import("./supervisor")>();
    return {
        ...real,
        Supervisor: class extends real.Supervisor {
            constructor() {
                super();
                given.supervisors.push(this);
            }
        },
    };
});

// THE HOST-ONLY FRAME loads the legacy supervisor only when it first needs it (host-entry.ts `legacySupervisor`):
// what it is given then is this test's, and each time it is started is counted.
vi.mock("./legacy-start", () => ({
    startLegacySupervisor: async () => {
        given.started++;
        return given.start!();
    },
}));

const NETWORK = "psibase.localhost:8080";
const SUPERVISOR = `http://supervisor.${NETWORK}`;
/** The app whose page asks, the dock's page, and the push's address. */
const APP = "tokens";
const PAGE = `http://${APP}.${NETWORK}`;
const DOCK = `http://home.${NETWORK}`;
const PUSH = "https://transact.psibase.localhost/push_transaction";

// WHO IS SIGNED IN: a name whose number reads back as the name, and one whose number is a hash of it (the tree's own
// coder says which is which; checked below and not assumed). Accounts are compared BY NUMBER.
const READABLE = "tkaghnhqw";
const HASHED = "tkbznonku";
const PEOPLE = [
    ["a readable name", READABLE],
    ["a hashed name", HASHED],
] as const;
const n = (name: string) => accountNumber(name);

/** A key as the vault is asked to sign with (DER SubjectPublicKeyInfo of secp256k1), a digest, and the vault's signature. */
const KEY = Uint8Array.from("3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798".match(/../g)!.map((b) => parseInt(b, 16)));
const DIGEST = new Uint8Array(32).fill(7);
const SIGNED = { ok: true, value: { signature: "ab".repeat(64) } };

/** A window as the frame sees it: what was posted to it. */
const aWindow = (answer?: (message: any) => void) => {
    const got: { message: any; to: string }[] = [];
    return {
        got,
        window: {
            postMessage: (message: unknown, to: string) => {
                got.push({ message, to });
                answer?.(message);
            },
        } as unknown as Window,
    };
};
/** What this frame hears: a message as the browser delivers it, from `source` at `origin`. */
const hears = (data: unknown, origin: string, source: Window) => window.dispatchEvent(Object.assign(new Event("message"), { data, origin, source }));

/**
 * THE DOCK'S PAGE, as Home answers the frame's question (Home ui/src/main.ts, the `ROLES_SUBMIT` listener): `says`,
 * for each question, the answers in order (none: it is silent). Each answer comes in a later turn, as a message does.
 */
const dockSays = { answers: (_asked: any): object[] => [], word: undefined as object | undefined };
const dock = aWindow((message) => {
    // (A legacy page's frame asks before each call, `ROLES_ASK`: `word`, or nothing at all.)
    if (message?.type === ROLES_ASK && dockSays.word) queueMicrotask(() => hears({ type: ROLES_ASK_REPLY, id: message.id, ...dockSays.word }, DOCK, dock.window));
    if (message?.type !== ROLES_SUBMIT) return;
    for (const answer of dockSays.answers(message)) queueMicrotask(() => hears({ type: ROLES_SUBMIT_REPLY, id: message.id, ...answer }, DOCK, dock.window));
});
/** The app's page: this frame's parent. */
const page = aWindow();
const asked = () => dock.got.filter((g) => g.message?.type === ROLES_SUBMIT);

/** As Home answers: no role in use. */
const NO_ROLE = () => [{ role: false }];
/** As Home answers a frame that hands it nothing while a role is in use: the role, then that the send could not be read. */
const A_ROLE = () => [{ role: true }, { role: true, done: true, ok: false, words: "the send could not be read" }];

/** WHERE THIS FRAME IS, as the browser says it: its parent, the top window, and the origins above it. */
const placed = (where: "under the dock" | "at the page's own address" | "the dock's own frame") => {
    const [parent, top, above] = where === "under the dock" ? [page.window, dock.window, [PAGE, DOCK]] : where === "at the page's own address" ? [page.window, page.window, [PAGE]] : [dock.window, dock.window, [DOCK]];
    Object.defineProperty(window, "parent", { configurable: true, value: parent });
    Object.defineProperty(window, "top", { configurable: true, value: top });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: above });
};

type Call = { plugin: string; method: string; caller: string | undefined };
type Added = { sender: string; service: string; method: string; data: Uint8Array };
/** Who the key store says the app is entered as (the played `host:accounts`). */
const entered = { user: READABLE as string };
/**
 * THE PLUGINS OF THE TRANSACTION'S MACHINERY, PLAYED for one legacy supervisor (as host-submit.test.ts plays them):
 * `finish-tx` has the key store sign (the vault's frame is asked, by message) and pushes exactly what was added,
 * through the supervisor's own door.
 */
const played = (supervisor: Supervisor) => {
    const calls: Call[] = [];
    const pushed: Uint8Array[] = [];
    let added: Added[] = [];
    const callerNow = () => (supervisor as unknown as { context?: { stack: { peek(depth: number): { service: string } | undefined } } }).context?.stack.peek(1)?.service;
    const plugin = (service: string, name: string, answer: (method: string, params: unknown[]) => unknown) => {
        const one = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        one.call = (_intf, method, params) => {
            calls.push({ plugin: `${service}:${name}`, method, caller: callerNow() });
            return answer(method, params);
        };
        return one;
    };
    const all = [
        plugin("host", "accounts", () => entered.user),
        plugin("host", "auth", () => "a-token"),
        plugin("transact", "admin", (method) => {
            if (method === "start-tx") added = [];
            // (As the real one: where nothing was added, nothing is signed and nothing is sent.)
            if (method === "finish-tx" && added.length > 0) {
                const signature = supervisor.sign(DIGEST, KEY);
                const request = { uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: packSignedTransaction(packTransaction(added, { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 }, [{ service: n("verify-sig"), data: KEY }]), [signature]) } };
                supervisor.checkOutgoing(request as never);
                pushed.push(request.body.val);
                supervisor.pushAnswered(request as never, { status: 200, headers: [], body: null } as never);
            }
            return null;
        }),
        plugin("transact", "plugin", (method, params) => {
            if (method === "add-action-to-transaction") added.push({ sender: entered.user, service: callerNow() ?? "", method: params[0] as string, data: params[1] as Uint8Array });
            return null;
        }),
        // THE APP'S OWN LEGACY PLUGIN, for a call of the older kind: `credit` adds an action of its service to the
        // open transaction; `balance` only reads, and says whom the host tells it is signed in.
        plugin(APP, "plugin", (method) => {
            if (method === "credit") {
                supervisor.call({ service: "transact", plugin: "plugin", intf: "api", method: "add-action-to-transaction", params: ["credit", new Uint8Array([1, 2, 3])] } as never);
                return "credited";
            }
            return `${String(supervisor.call({ service: "host", plugin: "accounts", intf: "api", method: "get-current-user", params: [] } as never))}:17`;
        }),
    ];
    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async function (this: Supervisor) {
        const plugins = (this as unknown as { plugins: { getServiceContext: (service: string) => { plugins: TestPlugin[] } } }).plugins;
        for (const p of all) {
            const ctx = plugins.getServiceContext(p.id.service);
            if (!ctx.plugins.some((e) => e.id.plugin === p.id.plugin)) ctx.plugins.push(p);
        }
    });
    return { calls, pushed };
};

/** Waits until the harness is where a loader needs it (a stop with its reason, and no claim about the frames). */
const until = (there: () => boolean, orElse: string) =>
    vi.waitFor(
        () => {
            if (!there()) throw new Error(orElse);
        },
        { timeout: 2500, interval: 5 },
    );

const OLDER = "the older frame (main.ts)";
const HOST_ONLY = "the host-only frame (host-entry.ts)";
/** One of the supervisor's frames, loaded: the `submit` its entry file gave the host, and what its legacy supervisor's plugins saw. */
type Frame = { submit: Legacy["submit"]; calls: Call[]; pushed: Uint8Array[] };
const frames: Record<string, Frame> = {};

/**
 * THE OLDER FRAME (main.ts), loaded as it is. It makes its legacy supervisor when it loads, and its host of client
 * plugins when the first page asks for one: the page's `open` is posted, as the page library posts it.
 */
const loadOlderFrame = async (): Promise<Frame> => {
    placed("under the dock");
    document.body.innerHTML = '<div id="app"></div>';
    const before = { legacy: given.legacy.length, supervisors: given.supervisors.length };
    await import("./main");
    const supervisor = given.supervisors[before.supervisors] as Supervisor;
    const seen = played(supervisor);
    // (The frame says it is ready once its startup is over: only then does it take a page's message.)
    await until(() => page.got.length + dock.got.length > 0, "the older frame did not say it is ready");
    hears({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "open" }, PAGE, page.window);
    await until(() => given.legacy.length === before.legacy + 1, "the older frame made no host of client plugins for the page's channel");
    return { submit: (given.legacy[before.legacy] as Legacy).submit, ...seen };
};

/**
 * THE HOST-ONLY FRAME (host-entry.ts), loaded as it is. It makes its host of client plugins when it loads, and loads
 * the legacy supervisor only where a transaction is signed here.
 */
const loadHostOnlyFrame = async (): Promise<Frame> => {
    placed("under the dock");
    const before = given.legacy.length;
    const { Supervisor: LegacySupervisor } = await import("./supervisor");
    const supervisor = new LegacySupervisor();
    const seen = played(supervisor);
    given.start = () => supervisor;
    await import("./host-entry");
    if (given.legacy.length !== before + 1) throw new Error("the host-only frame made no host of client plugins");
    return { submit: (given.legacy[before] as Legacy).submit, ...seen };
};

/** The page's app's own actions, as the host hands a plugin's transaction over. */
const own = (more: Partial<HostTransaction> = {}): HostTransaction => ({
    actions: [
        { service: APP, method: "credit", data: new Uint8Array([1, 2, 3]) },
        { service: APP, method: "burn", data: new Uint8Array([4]) },
    ],
    confirm: false,
    under: undefined,
    fuel: 0,
    opener: APP,
    ...more,
});
/**
 * How a submit ended: its receipt, or what it was refused with. One that has not ended `within` that many ms is said
 * as open (a bound, and no pace: the answer is taken the moment it is there, so a busy machine only makes this slower).
 */
const ended = async (submit: Promise<unknown>, within = 2000) => {
    let state: { open: true } | { receipt: unknown } | { refused: string; sent: boolean } = { open: true };
    void submit.then(
        (receipt) => (state = { receipt }),
        (e: Error) => (state = { refused: e.message, sent: wasSent(e) }),
    );
    for (const last = Date.now() + within; "open" in state && Date.now() < last; ) await new Promise((r) => setTimeout(r, 5));
    return state;
};
/** What left for the node, by NUMBER: each transaction's actions as (sender, service, method). */
const sent = (frame: Frame) => frame.pushed.map((tx) => actionsOf(transactionOfSigned(tx)).map((a) => [a.sender, a.service, a.method]));
const ownAs = (person: string) => [
    [n(person), n(APP), methodNumber("credit")],
    [n(person), n(APP), methodNumber("burn")],
];
const txCalls = (frame: Frame) => frame.calls.filter((c) => c.plugin.startsWith("transact")).map((c) => c.method);
const signatures = () => vault.request.mock.calls.filter((c) => (c[2] as { op?: string } | undefined)?.op === "ks/sign");

/** The timers the question to the dock set (`ROLE_ASK_MS`), held: a test lets one run when it says the dock was silent that long. */
const waits: (() => void)[] = [];
let timer: { mockRestore(): void } | undefined;
/** Waits until that many of them were set: the frame has asked the dock, and waits for its answer. */
const waiting = (count: number) => vi.waitFor(() => expect(waits).toHaveLength(count), { timeout: 2500, interval: 5 });

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${SUPERVISOR}/`);
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    frames[OLDER] = await loadOlderFrame();
    frames[HOST_ONLY] = await loadHostOnlyFrame();
});
beforeEach(() => {
    vault.request.mockReset();
    vault.request.mockResolvedValue(SIGNED);
    dock.got.length = 0;
    page.got.length = 0;
    waits.length = 0;
    dockSays.answers = () => [];
    dockSays.word = undefined;
    for (const frame of Object.values(frames)) {
        frame.calls.length = 0;
        frame.pushed.length = 0;
    }
    const real = globalThis.setTimeout;
    timer = vi.spyOn(globalThis, "setTimeout").mockImplementation(((then: () => void, ms?: number, ...rest: unknown[]) => {
        if (ms !== ROLE_ASK_MS) return real(then, ms, ...rest);
        waits.push(then);
        return 0;
    }) as never);
});
// (Only the clock is put back: the played plugins stay with their supervisor for the whole file.)
afterEach(() => timer?.mockRestore());

// THE NAMES OF THIS FILE: one reads back from its number, the other's number is a hash of it. (What the cases below
// stand on, and no claim about the frames: so it is a stop, and not a test.)
if (accountName(n(READABLE)) !== READABLE || !/^#[a-z2-7]{13}$/.test(accountName(n(HASHED))) || n(HASHED) >> 63n !== 1n) throw new Error("the names of this file are not one readable name and one hashed name");

/** What a submit, or a call, left behind: how often the vault's frame was asked to sign, the transactions begun, and what left for the node. */
const left = (frame: Frame) => ({ signatures: signatures().length, begun: txCalls(frame).filter((m) => m === "start-tx").length > 0, sent: sent(frame) });
const NOTHING = { signatures: 0, begun: false, sent: [] };
/** The question as the dock's page got it: where it was posted, and what it says. */
const questions = () => asked().map((g) => [g.to, g.message.app, g.message.user, g.message.as, g.message.actions]);

describe.each([OLDER, HOST_ONLY])("%s: a client plugin's transaction of the page's own app", (which) => {
    const frame = () => frames[which];

    // (The first case of the host-only frame: nothing was signed by it yet.)
    it.runIf(which === HOST_ONLY)("THE LEGACY PATH IS NOT LOADED for a transaction that is not signed here: under the dock in a role the frame asks the dock, refuses, and starts no legacy supervisor; where it signs, it starts one", async () => {
        placed("under the dock");
        dockSays.answers = A_ROLE;
        await ended(frame().submit(PAGE, READABLE, own()));
        expect(given.started).toBe(0);
        entered.user = READABLE;
        dockSays.answers = NO_ROLE;
        await ended(frame().submit(PAGE, READABLE, own()));
        expect(given.started).toBe(1);
    });

    describe.each(PEOPLE)("signed in under %s", (_kind, person) => {
        beforeEach(() => void (entered.user = person));

        it("UNDER THE DOCK, A ROLE IN USE: nothing is signed with the person's key and nothing is pushed; the page's call fails with the dock's refusal, as nothing sent", async () => {
            placed("under the dock");
            dockSays.answers = A_ROLE;
            const outcome = await ended(frame().submit(PAGE, person, own()));
            expect(outcome).toEqual({ refused: "Nothing was sent: you are acting as another account now. Load the page again", sent: false });
            // Not signed (the vault's frame was asked for nothing, and no transaction was begun), and not pushed.
            expect(left(frame())).toEqual(NOTHING);
            // The dock's page, at the top, was asked once, for the page's app and the person; nothing was handed to it.
            expect(questions()).toEqual([[DOCK, APP, person, undefined, []]]);
        });

        it("UNDER THE DOCK, NO ROLE IN USE (the dock's word): the page's own actions are signed and pushed as before, the person as sender", async () => {
            placed("under the dock");
            dockSays.answers = NO_ROLE;
            const outcome = await ended(frame().submit(PAGE, person, own()));
            expect(outcome).toEqual({ receipt: { block: 0, floor: 0 } });
            expect(left(frame())).toEqual({ signatures: 1, begun: true, sent: [ownAs(person)] });
            // (On the dock's word: it was asked, once.)
            expect(asked()).toHaveLength(1);
        });

        it("AT THE PAGE'S OWN ADDRESS (no dock above it): signed and pushed as before; nobody is asked and nothing is waited for", async () => {
            placed("at the page's own address");
            // (Nobody answers here and no wait is ended: the receipt comes by itself.)
            const outcome = await ended(frame().submit(PAGE, person, own()));
            expect({ outcome, ...left(frame()) }).toEqual({ outcome: { receipt: { block: 0, floor: 0 } }, signatures: 1, begun: true, sent: [ownAs(person)] });
            // The window above was posted no question, and no wait for an answer was begun.
            expect([page.got.filter((g) => g.message?.type === ROLES_SUBMIT).length, waits.length]).toEqual([0, 0]);
        });

        it("UNDER THE DOCK, THE DOCK DOES NOT ANSWER IN TIME: nothing is sent; until then the call waits, and it fails in one sentence of the kind that says nothing was sent", async () => {
            placed("under the dock");
            const submit = frame().submit(PAGE, person, own());
            // The dock says nothing: the call waits.
            expect(await ended(submit, 40)).toEqual({ open: true });
            // It was asked, the wait for its answer is the one that ends, and nothing is begun meanwhile.
            expect(asked()).toHaveLength(1);
            expect(waits).toHaveLength(1);
            expect(left(frame())).toEqual(NOTHING);
            // The time is up.
            waits[0]();
            expect(await ended(submit)).toEqual({ refused: "Nothing was sent: Home did not answer. Try again", sent: false });
            expect(left(frame())).toEqual(NOTHING);
        });

        it("THE DOCK'S ANSWER AFTER THE TIME IS UP CHANGES NOTHING: nothing is sent late on a late 'no role', and the call stays refused", async () => {
            placed("under the dock");
            const submit = frame().submit(PAGE, person, own());
            await waiting(1);
            waits[0]();
            await ended(submit);
            // (As a page that kept the dock's thread busy for the whole wait would have it: the timer first, the reply after.)
            hears({ type: ROLES_SUBMIT_REPLY, id: asked()[0].message.id, role: false }, DOCK, dock.window);
            await new Promise((r) => setTimeout(r, 50));
            expect(left(frame())).toEqual(NOTHING);
            expect(await ended(submit)).toEqual({ refused: "Nothing was sent: Home did not answer. Try again", sent: false });
        });

        // THE DOCK'S OWN FRAME (its page is this frame's parent, at the top), for a channel it carries for an app
        // (`view`): the same function. What a plugin made as a role account (`told`) is the dock's to unwind.
        const carried = (more: Partial<HostTransaction> = {}) => own({ view: APP, ...more });
        /** The app's own actions as the dock is handed them: hex. */
        const HANDED = [
            { service: APP, method: "credit", data: "010203" },
            { service: APP, method: "burn", data: "04" },
        ];

        it("THE DOCK'S OWN FRAME, A PLUGIN TOLD A ROLE ACCOUNT: what it made is handed to the dock with the account it was told; sent by the dock, the call is answered as done and nothing is signed here", async () => {
            placed("the dock's own frame");
            dockSays.answers = () => [{ role: true }, { role: true, done: true, ok: true, result: "sent", words: "as team" }];
            expect(await ended(frame().submit(DOCK, person, carried(), "team"))).toEqual({ receipt: { block: 0, floor: 0 } });
            // (The key store would have signed this one as the person: it is the dock's, and it is not signed here as well.)
            expect(left(frame())).toEqual(NOTHING);
            expect(questions()).toEqual([[DOCK, APP, person, "team", HANDED]]);
        });

        it("THE DOCK'S OWN FRAME, A PLUGIN TOLD A ROLE ACCOUNT, fuel put before its actions: the fuel prefix is left out of what the dock is handed", async () => {
            placed("the dock's own frame");
            dockSays.answers = () => [{ role: true }, { role: true, done: true, ok: true, result: "sent", words: "as team" }];
            // (One action of fuel before the app's own: the person's own send pays for itself, a role's carries none.)
            const withFuel = carried({ fuel: 1, actions: [{ service: "vserver", method: "refresh_res", data: new Uint8Array([9]) }, ...own().actions] });
            expect(await ended(frame().submit(DOCK, person, withFuel, "team"))).toEqual({ receipt: { block: 0, floor: 0 } });
            expect(asked().map((g) => g.message.actions)).toEqual([HANDED]);
        });

        it("THE DOCK'S OWN FRAME, A PLUGIN TOLD A ROLE ACCOUNT, and the send became a proposal: the call is never answered as done", async () => {
            placed("the dock's own frame");
            dockSays.answers = () => [{ role: true }, { role: true, done: true, ok: true, result: "proposed", words: "Proposed to team" }];
            expect(await ended(frame().submit(DOCK, person, carried(), "team"))).toEqual({ refused: "proposed: Proposed to team", sent: false });
        });

        it("THE DOCK'S OWN FRAME, A PLUGIN TOLD A ROLE ACCOUNT, and the dock says there is no role, or says nothing: nothing is sent, least of all with the person's key", async () => {
            placed("the dock's own frame");
            dockSays.answers = NO_ROLE;
            expect(await ended(frame().submit(DOCK, person, carried(), "team"))).toEqual({ refused: "Nothing was sent: this was made for an account you act as, and the dock did not take it", sent: false });
            dockSays.answers = () => [];
            const silent = frame().submit(DOCK, person, carried(), "team");
            await waiting(2);
            waits[1]();
            expect(await ended(silent)).toEqual({ refused: "Nothing was sent: this was made for an account you act as, and the dock did not take it", sent: false });
        });

        it("THE DOCK'S OWN FRAME, A PLUGIN TOLD A ROLE ACCOUNT, evidence attached: not handed over, and refused in words that say why", async () => {
            placed("the dock's own frame");
            dockSays.answers = () => [{ role: true }, { role: true, done: true, ok: false, words: "the send could not be read" }];
            const evidence = [{ verifyService: "tokens", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: APP }];
            expect(await ended(frame().submit(DOCK, person, carried({ evidence }), "team"))).toEqual({ refused: "Nothing was sent: a transaction with evidence attached cannot be sent in a role", sent: false });
            expect(asked().map((g) => g.message.actions)).toEqual([[]]);
        });

        it("THE DOCK'S OWN FRAME, A PLUGIN NOT TOLD A ROLE: signed on the dock's 'no role', and also where the dock is silent (as before: the rule for silence is for a page's own frame under the dock)", async () => {
            placed("the dock's own frame");
            dockSays.answers = NO_ROLE;
            expect(await ended(frame().submit(DOCK, person, carried()))).toEqual({ receipt: { block: 0, floor: 0 } });
            dockSays.answers = () => [];
            const silent = frame().submit(DOCK, person, carried());
            await waiting(2);
            waits[1]();
            expect(await ended(silent)).toEqual({ receipt: { block: 0, floor: 0 } });
            expect(sent(frame())).toEqual([ownAs(person), ownAs(person)]);
            // (Asked each time for the app the channel is the view of, with nothing handed over.)
            expect(questions()).toEqual([
                [DOCK, APP, person, undefined, []],
                [DOCK, APP, person, undefined, []],
            ]);
        });

        it("THE DOCK'S OWN FRAME, THE AUTH SERVICE OF AN ACCOUNT ON THE STACK (it acts for the person): signed as ever, and nobody is asked", async () => {
            placed("the dock's own frame");
            // (Nobody answers here and no wait is ended: the receipt comes by itself.)
            expect(await ended(frame().submit(DOCK, person, carried(), null))).toEqual({ receipt: { block: 0, floor: 0 } });
            expect(sent(frame())).toEqual([ownAs(person)]);
        });
    });
});

// ---------------------------------------------------------------------
// A CALL OF THE OLDER KIND (the page's `supervisor.functionCall`; main.ts hands it to supervisor.ts `entry`). Its
// transaction is made and signed inside the plugins, so the older frame asks the dock BEFORE the call whether the
// page's app is used in a role (`ROLES_ASK`). The same hole by this door: where the dock did not answer, the call ran
// as with no role and its transaction was signed with the person's key. Now the call still runs, and what it reads
// is read as ever, but ITS TRANSACTION IS NEITHER SIGNED NOR PUSHED, and the page's call fails with the words that
// nothing was sent.
describe("the older frame (main.ts): a call of the older kind from the page", () => {
    const frame = () => frames[OLDER];
    let calls = 0;
    /** The page calls its app's legacy plugin, as the page library posts it; `answer`: what the page was answered, once it was. */
    const called = (method: string) => {
        const id = `call-${++calls}`;
        hears({ type: FUNCTION_CALL_REQUEST, id, args: { service: APP, plugin: "plugin", intf: "api", method, params: [] } }, PAGE, page.window);
        return { answer: () => page.got.find((g) => g.message?.type === FUNCTION_CALL_RESPONSE && g.message.id === id) };
    };
    /** What the page's call was answered with: the plugin's answer, or the plugin error's producer and words. */
    const answered = async (call: ReturnType<typeof called>) => {
        await vi.waitFor(() => expect(call.answer()).toBeDefined(), { timeout: 2500, interval: 5 });
        const result = call.answer()!.message.result;
        return result?.name === "PluginErrorObject" ? { error: [result.pluginId.service, result.pluginId.plugin, result.message] } : result;
    };
    const pluginRan = () => frame().calls.filter((c) => c.plugin === `${APP}:plugin`).map((c) => c.method);
    const creditAs = (person: string) => [[n(person), n(APP), methodNumber("credit")]];

    describe.each(PEOPLE)("signed in under %s", (_kind, person) => {
        beforeEach(() => void (entered.user = person));

        it("UNDER THE DOCK, THE DOCK DOES NOT ANSWER IN TIME: the call runs, its transaction is neither signed nor pushed, and the page's call fails with the words that nothing was sent", async () => {
            placed("under the dock");
            const call = called("credit");
            await waiting(1);
            // The time is up.
            waits[0]();
            expect(await answered(call)).toEqual({ error: ["host", "roles", "Nothing was sent: Home did not answer. Try again"] });
            // The vault's frame was asked for no signature, and nothing left.
            expect({ signatures: signatures().length, sent: sent(frame()) }).toEqual({ signatures: 0, sent: [] });
            // The plugin ran, once, and added its action.
            expect(pluginRan()).toEqual(["credit"]);
        });

        it("UNDER THE DOCK, THE DOCK DOES NOT ANSWER IN TIME, a call that only reads: answered as ever, and told the person as with no role", async () => {
            placed("under the dock");
            const call = called("balance");
            await waiting(1);
            waits[0]();
            expect(await answered(call)).toBe(`${person}:17`);
        });

        it("UNDER THE DOCK, NO ROLE IN USE (the dock's word): the call's transaction is signed and pushed as before, the person as sender", async () => {
            placed("under the dock");
            dockSays.word = { role: "none" };
            const answer = await answered(called("credit"));
            expect({ answer, signatures: signatures().length, sent: sent(frame()) }).toEqual({ answer: "credited", signatures: 1, sent: [creditAs(person)] });
        });

        it("UNDER THE DOCK, A ROLE IN USE (the dock's word): as before, what the plugins added is handed to the dock with the account told, nothing is signed here, and the call is answered by how the dock's send ended", async () => {
            placed("under the dock");
            dockSays.word = { role: "role", as: "team" };
            dockSays.answers = () => [{ role: true }, { role: true, done: true, ok: true, result: "sent", words: "as team" }];
            const answer = await answered(called("credit"));
            expect({ answer, handed: asked().map((g) => [g.to, g.message.app, g.message.as, g.message.actions]), signatures: signatures().length, sent: sent(frame()) }).toEqual({
                answer: "credited",
                handed: [[DOCK, APP, "team", [{ service: APP, method: "credit", data: "010203" }]]],
                signatures: 0,
                sent: [],
            });
        });

        it("AT THE PAGE'S OWN ADDRESS (no dock above it): signed and pushed as before; nobody is asked and nothing is waited for", async () => {
            placed("at the page's own address");
            // (Nobody answers here and no wait is ended: the answer comes by itself.)
            const answer = await answered(called("credit"));
            expect({ answer, signatures: signatures().length, sent: sent(frame()) }).toEqual({ answer: "credited", signatures: 1, sent: [creditAs(person)] });
            // The window above was posted no question, and no wait for an answer was begun.
            expect([page.got.filter((g) => g.message?.type === ROLES_ASK).length, waits.length]).toEqual([0, 0]);
        });
    });
});
