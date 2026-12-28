// AN ARRIVING ACCOUNT'S SESSION COOKIE LASTS AS LONG AS ITS TOKEN (arrive.ts): asked through the frame's one door, the
// `arrive/finish` message of the app's page that holds it. The vault's frame, the node and the legacy supervisor are
// stand-ins that record; the clock is set, never waited for.
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const NETWORK = "net.example:8443";
const APP_ORIGIN = `https://shop.${NETWORK}`;
/** The dock's own page (host/origin.ts `DOCK_APP`). */
const DOCK_ORIGIN = `https://home.${NETWORK}`;
const NOW = Date.parse("2026-12-02T12:00:00Z");
const SECONDS = NOW / 1000;
const part = (text: string) => Buffer.from(text).toString("base64url");
const jwt = (claims: unknown) => `${part('{"typ":"JWT"}')}.${part(JSON.stringify(claims))}.c2ln`;

/** The vault's frame under this one: an account arrived for the app, with its sign-in; its keys are under this app's pages. */
/** (`apart`: the browser keeps the vault's frame apart from the vault's own pages, and the frame says so.) */
/** (`guest`: the vault's page signed the guest's login for the supervisor too, and the frame hands it on. `accounts`: whose keys the frame says are under this app's pages.) */
const vault = vi.hoisted(() => ({ asked: [] as { op: string; app: string }[], apart: false, guest: false, accounts: ["alice"] }));
/** When the vault's frame says the account's keys were placed for the app. */
const PLACED = vi.hoisted(() => 1797774710212);
vi.mock("./vault-client", () => ({
    vaultRequest: async (_service: string, _account: string, request: { op: string; app: string }) => {
        vault.asked.push(request);
        if (request.op === "ks/arrived")
            return {
                ok: true,
                value: { account: "alice", login: part("the sign-in the vault's page signed"), ...(vault.guest ? { guest: { key: "3036", sig: "00", exp: Math.floor(Date.now() / 1000) + 110 } } : {}) },
            };
        if (request.op === "ks/held") return { ok: true, value: { partition: vault.apart, accounts: vault.accounts, at: PLACED } };
        return { ok: false, code: "unavailable" };
    },
}));
/** The plugins, told who the app is entered as; and what went with each telling (`handed`: the vault's frame's answer, for the note of what was taken up). */
const entered = vi.hoisted(() => [] as [string, string][]);
const handed = vi.hoisted(() => [] as unknown[]);
vi.mock("./legacy-start", () => ({
    startLegacySupervisor: async () => ({
        arrivedAs: async (origin: string, account: string, held?: unknown) => {
            entered.push([origin, account]);
            handed.push(held);
        },
    }),
}));

/** The node: the session it answers the sign-in with, whether it takes a guest's login (`guest`), whether it refuses to set a host's cookie (`refuses`), and every request it was sent. */
const node = { token: "", guest: false, refuses: false, seen: [] as { url: string; init: RequestInit }[] };
/** What the node was asked to set as the app host's cookie, in order. */
const cookies = () => node.seen.filter((s) => s.url === `${APP_ORIGIN}/common/set-host-cookie`).map((s) => JSON.parse(s.init.body as string) as unknown);

/** THE APP'S PAGE: this frame's parent and the top window. What the frame told it, who waits for which answer, and at which origin the page that asked is. */
const heard = new Map<string, (message: { type: string }) => void>();
const askedFrom = new Map<string, string>();
const page = {
    postMessage: (message: { id: string; type: string }, to: string) => {
        expect(to).toBe(askedFrom.get(message.id));
        heard.get(message.id)?.(message);
    },
} as unknown as Window;
/** The page says `arrive/finish` (`from`: its origin, an app's unless said); answers what the frame tells it for that message. */
const finish = (id: string, from = APP_ORIGIN) =>
    new Promise<{ type: string }>((resolve) => {
        heard.set(id, resolve);
        askedFrom.set(id, from);
        window.dispatchEvent(new MessageEvent("message", { data: { v: 1, id, type: "arrive/finish" }, origin: from, source: page }));
    });

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/arrive.html`);
    // (This document's origin, as a browser has it; its parent and top: the app's page, and nothing above it.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: page });
    Object.defineProperty(window, "top", { configurable: true, value: page });
    vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
        node.seen.push({ url, init });
        if (url === `https://transact.${NETWORK}/login`) return { ok: true, json: async () => ({ access_token: node.token }) };
        if (url === `https://transact.${NETWORK}/guest-login`) return node.guest ? { ok: true, json: async () => ({ access_token: "the guest's session", guest: "g", exp: SECONDS + 3600 }) } : { ok: false };
        return { ok: !node.refuses && [APP_ORIGIN, DOCK_ORIGIN].some((origin) => url === `${origin}/common/set-host-cookie`) };
    });
    await import("./arrive");
});
afterAll(() => vi.unstubAllGlobals());
beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(NOW);
    window.localStorage.clear();
    node.seen.length = 0;
    node.guest = false;
    node.refuses = false;
    vault.asked.length = 0;
    vault.apart = false;
    vault.guest = false;
    vault.accounts = ["alice"];
    entered.length = 0;
    handed.length = 0;
});
afterEach(() => vi.useRealTimers());

describe("WHOSE STORAGE THE ARRIVING FRAME SEES, by the word of the vault's frame beside it (signed-mark.ts `vaultSaid`; gofractally/psibase#3190)", () => {
    const MARK = "psibase.own-page.v1";
    it("the vault's frame is NOT kept apart: this frame's storage is the sign-in pages' own, and it leaves the mark that says so", async () => {
        node.token = jwt({ sub: "alice", exp: SECONDS + 3600 });
        expect((await finish("shared")).type).toBe("arrive/done");
        expect(vault.asked.map((asked) => asked.op)).toContain("ks/held");
        expect(window.localStorage.getItem(MARK)).not.toBeNull();
    });
    it("the vault's frame IS kept apart: no mark is left, and the plugins are told who arrived all the same", async () => {
        vault.apart = true;
        node.token = jwt({ sub: "alice", exp: SECONDS + 3600 });
        await finish("apart");
        expect(vault.asked.map((asked) => asked.op)).toContain("ks/held");
        expect(entered).toEqual([[APP_ORIGIN, "alice"]]);
        expect(window.localStorage.getItem(MARK)).toBeNull();
    });
    it("WHAT THE VAULT'S FRAME ANSWERED GOES WITH THE TELLING, as it came: the plugins' side notes the arrival as this storage's taking up from it (supervisor.ts `arrivedAs`)", async () => {
        vault.apart = true;
        node.token = jwt({ sub: "alice", exp: SECONDS + 3600 });
        await finish("apart, handed");
        expect(handed).toEqual([{ partition: true, accounts: ["alice"], at: PLACED }]);
        // (Where it is not kept apart its word is handed on all the same: the other side reads it, and notes nothing there.)
        vault.apart = false;
        await finish("shared, handed");
        expect(handed[1]).toEqual({ partition: false, accounts: ["alice"], at: PLACED });
    });
});

describe("AN ARRIVING ACCOUNT'S SESSION: the app host's cookie is set for as long as the token has left", () => {
    it("the node is asked to keep the session for exactly the seconds the token has left: an hour, a minute and a half, a quarter of a year, one second", async () => {
        const lives = [
            ["hour", 3600],
            ["short", 90],
            ["quarter", 90 * 24 * 3600],
            ["second", 1],
        ] as const;
        for (const [id, life] of lives) {
            node.token = jwt({ sub: "alice", exp: SECONDS + life });
            expect((await finish(id)).type, id).toBe("arrive/done");
            expect(cookies().at(-1), id).toEqual({ name: "SESSION", value: node.token, maxAge: life, httpOnly: true });
        }
        expect(cookies()).toHaveLength(lives.length);
        // (The sign-in was exchanged at the node, and the plugins were told who the app is entered as: the round was whole.)
        expect(node.seen.map((s) => s.url).slice(0, 2)).toEqual([`https://transact.${NETWORK}/login`, `${APP_ORIGIN}/common/set-host-cookie`]);
        expect(entered).toEqual(lives.map(() => [APP_ORIGIN, "alice"]));
    });

    /** Tokens with NO LIFE LEFT by the clock: [the token's exp in seconds from NOW, the clock in milliseconds from NOW]. */
    const OUT: Record<string, [number, number]> = {
        "runs-out-now": [0, 0],
        "ran-out-a-second-ago": [-1, 0],
        "ran-out-a-year-ago": [-365 * 24 * 3600, 0],
        "less-than-a-second-left": [1, 400],
    };
    /** The page's round for each of them, in turn; answers what the page heard. */
    const arriveOut = async (round: string) => {
        const told: string[] = [];
        for (const [id, [exp, clock]] of Object.entries(OUT)) {
            vi.setSystemTime(NOW + clock);
            node.token = jwt({ sub: "alice", exp: SECONDS + exp });
            told.push((await finish(`${round}-${id}`)).type);
        }
        return told;
    };
    it("a session whose token has NO LIFE LEFT is no session: the page hears that nothing waited, and the plugins are not told", async () => {
        expect(await arriveOut("told")).toEqual(Object.keys(OUT).map(() => "arrive/nothing"));
        expect(entered).toEqual([]);
    });
    it("for a token with no life left the node is asked for NO COOKIE: the sign-in was exchanged and nothing else was asked", async () => {
        await arriveOut("asked");
        expect(cookies()).toEqual([]);
        expect(node.seen.map((s) => s.url)).toEqual(Object.keys(OUT).map(() => `https://transact.${NETWORK}/login`));
    });
    it("a session whose token does not say when it runs out is not set at all: the node is not asked, the plugins are not told, and the page hears that nothing waited", async () => {
        // (Which tokens say nothing readable: token-life.test.ts.)
        const tokens = { "no-exp": jwt({ sub: "alice" }), "exp-not-a-number": jwt({ sub: "alice", exp: null }), "not-a-token": "not-a-token" };
        for (const [id, token] of Object.entries(tokens)) {
            node.token = token;
            expect((await finish(id)).type, id).toBe("arrive/nothing");
        }
        expect(node.seen.map((s) => s.url)).toEqual(Object.keys(tokens).map(() => `https://transact.${NETWORK}/login`));
        expect(cookies()).toEqual([]);
        expect(entered).toEqual([]);
    });
});

// (gofractally/psibase#3413. The sign-in pages keep their own session only if one of them is opened while the guest's
// login is still good, two minutes; where this frame's storage is kept apart nothing else brings the person to one.)
describe("A NEW ACCOUNT WHERE THIS FRAME'S STORAGE IS KEPT APART GOES ROUND BY THE SIGN-IN PAGE ONCE, AT ONCE (gofractally/psibase#3413)", () => {
    /** One arrival: whether the vault's frame says it is kept apart, and whether a guest's login came with the arrival and the node takes it. Answers what the page heard. */
    const arrive = async (id: string, how: { apart: boolean; signed: boolean; taken: boolean }) => {
        vault.apart = how.apart;
        vault.guest = how.signed;
        node.guest = how.taken;
        node.token = jwt({ sub: "alice", exp: SECONDS + 3600 });
        return (await finish(id)).type;
    };
    /** What is noted for the sign-in pages, taken up as one of them takes it up (arrived-list.ts `settleArrivals`). */
    const noted = async () => (await (await import("./arrived-list")).settleArrivals(`https://transact.${NETWORK}/guest-login`)).map((a) => `${a.account} at ${a.app}, ${a.proof ? "with" : "without"} the guest's login`);
    beforeEach(async () => (await import("./arrived-list")).forgetArrivals());

    it("kept apart, and the node took the guest's login from this frame a moment ago: the page hears `arrive/nothing`, on which it sends the person round by the sign-in page with the vault's request. All of the arrival was done first: the host has its session, the plugins were told who arrived, and the arrival is noted for the sign-in pages with the guest's login", async () => {
        // FAULT (the frame answers `done` where it is kept apart, as before #3413: no sign-in page is passed, and one opened two minutes later has no login left to exchange): red here.
        expect(await arrive("apart, guest", { apart: true, signed: true, taken: true })).toBe("arrive/nothing");
        expect(cookies()).toEqual([{ name: "SESSION", value: node.token, maxAge: 3600, httpOnly: true }]);
        // FAULT (the page is answered before the plugins are told, as for an arrival whose keys are not under the app's pages): red here.
        expect(entered).toEqual([[APP_ORIGIN, "alice"]]);
        expect(await noted()).toEqual(["alice at shop, with the guest's login"]);
    });

    it("NOT kept apart: `arrive/done`, as ever. This frame's storage is the sign-in pages' own: the guest's session is kept there at once, and no page has a login left to exchange", async () => {
        // FAULT (every arrival with a guest's login is sent round by the sign-in page, whatever the storage): red here.
        expect(await arrive("shared, guest", { apart: false, signed: true, taken: true })).toBe("arrive/done");
        expect(entered).toEqual([[APP_ORIGIN, "alice"]]);
    });

    it("kept apart, and NO guest's login was taken here (the vault's page signed none; or it signed one and the node refused it): `arrive/done`, as before. A sign-in page would have nothing to make its session from, and would show its first screen at the end of a sign-up", async () => {
        // FAULT (kept apart alone sends the person round, guest's login or none): red here.
        expect([await arrive("apart, none signed", { apart: true, signed: false, taken: true }), await arrive("apart, refused", { apart: true, signed: true, taken: false })]).toEqual(["arrive/done", "arrive/done"]);
    });

    it("AN ARRIVAL WHOSE KEYS ARE NOT UNDER THIS APP'S PAGES is as it was: `arrive/nothing`, BEFORE the plugins are told, with a guest's login or without one", async () => {
        vault.accounts = [];
        expect([await arrive("no keys, guest", { apart: true, signed: true, taken: true }), await arrive("no keys, none", { apart: true, signed: false, taken: false })]).toEqual(["arrive/nothing", "arrive/nothing"]);
        // FAULT (an arrival without keys is told to the plugins before the page is answered, as one with keys now is): red here.
        expect(entered).toEqual([]);
    });
});

describe("A PAGE AT ONE OF THE NODE'S OWN SERVICES HOLDS THIS FRAME AND ASKS IT TO FINISH AN ARRIVAL (sign-in/node-own.ts; gofractally/psibase#3386)", () => {
    it("it is not served: the vault's frame is asked nothing for that host, so no sign-in is exchanged and no session is set there; the same message from an app's page is served", async () => {
        node.token = jwt({ sub: "alice", exp: SECONDS + 3600 });
        window.dispatchEvent(new MessageEvent("message", { data: { v: 1, id: "the node's own", type: "arrive/finish" }, origin: `https://x-events.${NETWORK}`, source: page }));
        // (The frame asks the vault's frame before anything else, in the same turn as the message: what it asked is there now.)
        // FAULT (the arriving frame serves a page whatever its host's name, sign-in/node-own.ts not asked): red here: it asked for an arrival at `x-events`.
        expect(vault.asked).toEqual([]);
        const served = finish("an app's");
        // FAULT (the arriving frame serves no page at all): red here.
        expect(vault.asked).toEqual([{ op: "ks/arrived", app: "shop" }]);
        await served;
    });
});

// gofractally/psibase#3452. Somebody signed out of the dock in this browser, and the note of this host that the dock
// was left stands (left-list.ts `noteAskerLeft`). A sign-up then ends in the dock: the person is in it by their own
// doing. The dock's page names the account from the node's word, before the frame under it has entered and dropped the
// note; so THIS frame drops it, ONCE THE DOCK'S HOST HAS ITS SESSION and not before (host/entered-as.ts
// `askerEnteredByPerson`). The note is the real one, in this document's own cookies.
describe("A NEW ACCOUNT ARRIVES AT THE DOCK IN A BROWSER THAT HAD LEFT IT: the standing note that the dock was left (gofractally/psibase#3452)", () => {
    const note = () => import("./left-list");
    /** The dock was left in this browser; then an arrival at the page of `from`. Answers what the page heard, and whether the note stands after it. */
    const arriveLeft = async (id: string, from: string) => {
        const { noteAskerLeft, askerLeft } = await note();
        noteAskerLeft("home");
        node.token = jwt({ sub: "alice", exp: SECONDS + 3600 });
        const told = (await finish(id, from)).type;
        return { told, stands: askerLeft("home") };
    };
    afterEach(async () => (await note()).forgetAskerLeft("home"));

    it("the arrival is at THE DOCK and its host has its session: the note is dropped", async () => {
        // FAULT (the arriving frame drops nothing: the note stands until the frame under the dock's page enters): red here.
        expect(await arriveLeft("dock, session set", DOCK_ORIGIN)).toEqual({ told: "arrive/done", stands: false });
    });

    it("the arrival is at the dock and THE NODE DID NOT SET THE HOST'S SESSION: the note stands. Nobody is in the dock", async () => {
        node.refuses = true;
        // FAULT (the note dropped before the session is known to be set): red here.
        expect(await arriveLeft("dock, session refused", DOCK_ORIGIN)).toEqual({ told: "arrive/nothing", stands: true });
    });

    it("the arrival is at ANOTHER APP, whose host has its session: the dock's note stands", async () => {
        // FAULT (the app is not asked: an arrival anywhere drops the dock's note): red here.
        expect(await arriveLeft("an app, session set", APP_ORIGIN)).toEqual({ told: "arrive/done", stands: true });
    });
});
