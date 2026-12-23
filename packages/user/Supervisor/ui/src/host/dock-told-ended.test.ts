// A CALL THE DOCK MAKES WHILE ITS CHANNEL TO AN APP'S PLUGIN MOVES TO ANOTHER HOST: WHAT THE DOCK IS TOLD OF IT IS
// WHAT BECAME OF IT (gofractally/psibase#3183).
//
// Two real halves, joined as a browser joins them: the dock's carrier (Home ui/src/carry.ts), which posts to the
// supervisor's frame and hears what the frame posts back; and the supervisor's frame (./frame.ts) with its real
// link to a host (./remote.ts), which holds a page's request while the page is between two hosts and hands it to
// the host the page is entered on next. (The hosts are stand-ins that record what they were handed and answer it.
// What one window posts to the other is delivered later, in the order posted, as a browser delivers it. This file
// is here, and not with the carrier, because the frame needs a document.)
//
// When a role is entered the dock's channel to an app's plugin moves to the role's host. The dock hears of it in two
// states: "starting" on no host (session 0), said by the frame; then the role's host's own, said by that host when
// it is up. A call the dock makes BETWEEN those two is handed to the role's host, which carries it out and answers:
// by the frame, which holds it while the page is on no host (frame.ts: a request waits for `entering`), or, once the
// page is on the role's host and that host is still starting, by the link to it, where it waits its turn
// (remote.ts). The carrier ended every call at the role's host's first state, so a call WITH A PRESS BEHIND IT was
// told "the session ended" and was done. It ends them now by the page library's rule (carry.ts `sessionOver`): that
// first state is no change, and the dock is told the host's answer.
//
// THE MESSAGES CAN CROSS: a call made before the dock has heard "starting" reaches the frame after it began the move.
// The frame held it for the next account's host, which carried it out. EVERY CALL OF THE DOCK'S NOW NAMES THE ACCOUNT
// ITS CHANNEL WAS LAST TOLD (carry.ts `asked`; the frame's own check, ./call-as.ts): the frame refuses such a call, no
// host carries it out, and the dock is told "the session ended" of a call that was not made. And BEFORE A CHANNEL'S
// FIRST STATE, when no account can be named, a call with a press behind it is not sent at all.
//
// THE MOMENT IS HELD OPEN HERE, NOT MET BY LUCK, in each of its two halves: the frame's making of a host waits until
// the test lets it (the page is on no host meanwhile); or a role's host itself does not start until the test lets
// it (the page is on it, and it has said nothing).
import { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { carrier } from "../../../../Home/ui/src/carry";
import type { Channel } from "./host";
import { fakeIndexedDb } from "./idb-fake";

type Seen = { as: string; calls: { app: string; id: number; method: string }[] };
const hosts = vi.hoisted(() => ({
    /** Every host made, with what it was handed. */
    made: [] as unknown[],
    sessions: 0,
    /** While set, THE FRAME'S MAKING of a host waits for it (what it awaits before a page is on the host). */
    making: undefined as Promise<void> | undefined,
    /** While set for an account, THAT ROLE'S HOST does not start before it (the page is on it already). */
    starting: {} as Record<string, Promise<void> | undefined>,
    /** While set: the account whose host CANNOT BE MADE. */
    failing: undefined as string | undefined,
    /** While set, THE FRAME'S READ OF WHO IS SIGNED IN waits for it (what it reads before it puts a page on a host). */
    reading: undefined as Promise<void> | undefined,
    /** The methods of the calls the frame handed to a host's link, in order. */
    linked: [] as string[],
}));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
// (What a host is made of. A ROLE'S host waits here while a test holds it: the time a real host takes to start.)
vi.mock("./deps", () => ({
    makeDeps: async (given: { told?: string }) => {
        if (given.told) await hosts.starting[given.told];
        return given;
    },
}));
// (The frame's link to a host is the real one; what the frame hands to it is noted.)
vi.mock("./remote", async (original) => {
    const real = await original<typeof import("./remote")>();
    return {
        ...real,
        remoteHost: (...given: Parameters<typeof real.remoteHost>) => {
            // (A host that cannot be made, while a test says so: the frame's own making of it fails.)
            if (hosts.failing !== undefined && (given[1] as { told?: string }).told === hosts.failing) throw new Error("no room");
            const link = real.remoteHost(...given);
            return {
                ...link,
                call: (...call: Parameters<typeof link.call>) => {
                    hosts.linked.push(call[2]);
                    return link.call(...call);
                },
            };
        },
    };
});
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen: Seen;
        /** Each host has its own session's number, as in a browser. */
        session = ++hosts.sessions * 1000;
        constructor(deps: { user: string; told?: string }) {
            this.seen = { as: deps.told ?? deps.user, calls: [] };
            hosts.made.push(this.seen);
        }
        /** A page is entered here: it is told this host's state, with its session. */
        attach(channel: Channel) {
            channel.send({ kind: "state", state: { status: "live", reason: "", user: this.seen.as, service: channel.app, session: this.session } } as never);
        }
        detach() {}
        /** A call handed to this host: its plugin carries it out and answers (all but "slow", which is still under way). */
        call(channel: Channel, id: number, method: string) {
            this.seen.calls.push({ app: channel.app, id, method });
            if (method !== "slow") channel.send({ kind: "reply", id, ok: true, json: JSON.stringify({ done: method, by: this.seen.as }) } as never);
        }
        live() {}
        notBelow() {}
        settled() {
            return Promise.resolve();
        }
        end() {}
    },
}));
// WHO IS ENTERED: this device's record says alice for every app, and the sealed record cannot be read here.
vi.mock("../sign-in/device", async (original) => ({ ...(await original<typeof import("../sign-in/device")>()), accountFor: () => "alice" }));
vi.mock("./session-reader", () => ({
    readSession: async () => {
        await hosts.reading;
        return { ok: false, why: "not read in this test" };
    },
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
const SHOP = "dock/shop";
const ENDED = "the session ended";
const made = () => hosts.made as Seen[];
/** What the hosts of `as` were handed, by method. */
const handedTo = (as: string) =>
    made()
        .filter((h) => h.as === as)
        .flatMap((h) => h.calls.map((c) => c.method));

/** A window's `postMessage` arrives later, as a task of its own, in the order posted. */
const later = (deliver: () => void) => void setTimeout(deliver, 0);
const turns = async (n: number) => {
    for (let i = 0; i < n; ++i) await new Promise((r) => setTimeout(r, 0));
};
type Posted = { channel?: string; payload?: { kind?: string; id?: number; ok?: boolean; code?: string; message?: string; state?: { status?: string; reason?: string; session?: number; user?: string } } };
/** The account the frame says the dock's channel to the shop is "starting" as, on no host; undefined: the message is not that. */
const startingAs = (m: Posted) => (m.channel === SHOP && m.payload?.kind === "state" && m.payload.state?.status === "starting" && m.payload.state.session === 0 ? m.payload.state.user : undefined);
/** What the frame posted to the dock's window, in the order the dock heard it. */
const posted: Posted[] = [];
/** What the dock posted to the frame, in the order the frame received it. */
const received: { channel?: string; action?: string; method?: string; id?: number; as?: string; intent?: boolean }[] = [];
/** What a test does the moment THE FRAME SAYS the dock's channel to the shop is "starting" as an account (in the frame's own turn: the dock has not heard it). */
let asTheFrameSaysStarting: ((as: string) => void) | undefined;
/** What the dock does the moment IT HEARS that: set by a test. */
let asTheDockHearsStarting: ((as: string) => void) | undefined;
let carry: ReturnType<typeof carrier>;
/** THE DOCK'S TOP PAGE: this frame's parent, and the top window. What the frame posts to it, the carrier hears. */
const dockWindow = {
    postMessage: (message: Posted) => {
        const as = startingAs(message);
        if (as !== undefined) asTheFrameSaysStarting?.(as);
        later(() => {
            posted.push(message);
            // (Before the dock's page has its carrier nothing hears.)
            carry?.back(message);
            if (as !== undefined) asTheDockHearsStarting?.(as);
        });
    },
} as unknown as Window;
/** The network's chain id, as the frame is given it: a promise. This one a test can hold (`hosts.making`). */
const chainId = {
    then: (done: (id: string) => unknown, failed?: (why: unknown) => unknown) =>
        (hosts.making ?? Promise.resolve())
            .then(() => "c0ffee")
            .then(done, failed),
} as unknown as Promise<string>;

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: dockWindow });
    Object.defineProperty(window, "top", { configurable: true, value: dockWindow });
    Object.defineProperty(window, "indexedDB", { configurable: true, value: fakeIndexedDb().idb });
    vi.stubGlobal("BroadcastChannel", undefined);
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost(
        {
            identity: async () => ({ user: "alice", token: "t" }),
            submit: async () => ({ block: 5, floor: 5 }),
            // (The chain, for a role: alice's own sign-in service; and the accounts `team` and `crew`, whose own service is `guild` and says alice may approve.)
            rolesAuthOf: async () => "auth-sig",
            rolesLevel: async () => ({ service: "guild", level: "approve" }),
        } as never,
        chainId,
    ).handle;
    carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        // (The dock's page posts to the frame it holds: the message, its own origin, its own window.)
        post: (message) => {
            expect(isClientPluginRequest(message)).toBe(true);
            expect((message as { type?: unknown }).type).toBe(CLIENT_PLUGIN_REQUEST);
            later(() => {
                received.push(message as (typeof received)[number]);
                frame({ data: message, origin: DOCK, source: dockWindow } as unknown as MessageEvent);
            });
        },
        tell: () => undefined,
        who: () => "alice",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
        // (`team`, `crew` and `wreck` are roles the dock itself entered: a host that runs as one runs for alice.)
        onStack: (account: string) => account === "team" || account === "crew" || account === "wreck",
    } as Parameters<typeof carrier>[0]);
});
afterAll(() => vi.unstubAllGlobals());

/** How a call of the dock's ended, as the dock was told. */
const told = (call: Promise<unknown>) =>
    call.then(
        (answer) => `answered ${JSON.stringify(answer)}`,
        (why: Error) => why.message,
    );
/** The state the dock heard last on its channel to the shop. */
const stateNow = () => posted.filter((m) => m.channel === SHOP && m.payload?.kind === "state").at(-1)?.payload?.state;
/** The dock says the role in use, on its own channel; the frame confirms it and moves every page. */
const enters = (account: string) => carry.roles("roles-use", "alice", { account, stack: [account] });
/** The channel is on a host of `account`'s, and that host has said so. */
const onAHostOf = async (account: string) => {
    await vi.waitFor(() => expect(stateNow()).toMatchObject({ status: "live", user: account }));
    await turns(5);
};
/** The dock says no role is in use: the channel is on a host of the person's again. */
const asThePerson = async () => {
    await carry.roles("roles-use", "alice", {});
    await onAHostOf("alice");
};
/** THE PERSON PRESSES: a call that may do more than read (the carrier's `intent`). What the dock is told of it, when it is. */
const presses = (method: string) => {
    const press: { theDockWasTold?: string } = {};
    void told(carry.intent("shop", method, { what: "one" })).then((said) => void (press.theDockWasTold = said));
    return press;
};
const theFrameHas = (method: string) => vi.waitFor(() => expect(received.some((m) => m.channel === SHOP && m.action === "call" && m.method === method)).toBe(true));
/** Where a call is: whether the frame handed it to a host's link, and the accounts of the hosts that were handed it and carried it out. */
const whereIs = (method: string) => ({
    theFrameHandedItToAHostsLink: hosts.linked.includes(method),
    carriedOutByTheHostOf: made()
        .filter((h) => h.calls.some((c) => c.method === method))
        .map((h) => h.as),
});
/** A hold a test lets go of. */
const holds: (() => void)[] = [];
const hold = () => {
    let letGo = () => {};
    const held = new Promise<void>((r) => (letGo = r));
    holds.push(letGo);
    return { held, letGo };
};
// (A test that fails half way leaves nothing held and nothing set for the tests after it: each is red only for its own reason.)
afterEach(() => {
    holds.splice(0).forEach((letGo) => letGo());
    hosts.making = hosts.reading = undefined;
    hosts.starting = {};
    hosts.failing = undefined;
    asTheFrameSaysStarting = asTheDockHearsStarting = undefined;
});
/**
 * WHAT THE DOCK IS TOLD OF A PRESSED CALL IS WHAT BECAME OF IT. Carried out: by the host of the account it was
 * pressed as and by no other, and the dock is told that host's answer. Not carried out: the dock is told so, in
 * whatever words. Never "it ended" of a call that was carried out, and never carried out as another account.
 */
const whatBecameOfIt = (method: string, pressedAs: string, facts: { carriedOutByTheHostOf: string[] }) =>
    facts.carriedOutByTheHostOf.length
        ? { theDockWasTold: `answered {"done":"${method}","by":"${pressedAs}"}`, carriedOutByTheHostOf: [pressedAs] }
        : { theDockWasTold: expect.not.stringMatching(/^answered /), carriedOutByTheHostOf: [] };

describe("a role is entered: the dock's channel to an app's plugin moves from the person's host to the role's", () => {
    it("THE CHANNEL AS IT IS BEFORE: a call is handed to the person's host, and the dock is told its answer", async () => {
        expect(await told(carry.ask("shop", "list"))).toBe('answered {"done":"list","by":"alice"}');
        expect(handedTo("alice")).toEqual(["list"]);
    });

    it("A CALL WITH A PRESS BEHIND IT, MADE WHILE THE PAGE IS ON NO HOST (the frame holds it): the role's host carries it out, and the dock is told that host's answer", async () => {
        const making = hold();
        // (The frame's making is held from the moment the frame says "starting": what it read before that is not held.)
        asTheFrameSaysStarting = () => void ((hosts.making = making.held), (asTheFrameSaysStarting = undefined));
        let press: ReturnType<typeof presses> | undefined;
        asTheDockHearsStarting = () => void ((asTheDockHearsStarting = undefined), (press = presses("buy")));
        const entered = enters("team");
        await theFrameHas("buy");
        await turns(5);
        // (THE FRAME HOLDS IT: handed to no host's link, to no host, and the dock told nothing.)
        expect({ ...whereIs("buy"), ...press }).toEqual({ theFrameHandedItToAHostsLink: false, carriedOutByTheHostOf: [] });
        making.letGo();
        hosts.making = undefined;
        await entered;
        await onAHostOf("team");
        const facts = { ...press, carriedOutByTheHostOf: whereIs("buy").carriedOutByTheHostOf };
        expect(facts, "what the dock is told of a pressed call is what became of it").toEqual(whatBecameOfIt("buy", "team", facts));
        expect(facts.carriedOutByTheHostOf).toEqual(["team"]);
    });

    it("A CALL WITH A PRESS BEHIND IT, MADE WHILE THE ROLE'S HOST IS STILL STARTING (the page is on it; it has said nothing): that host carries it out, and the dock is told its answer", async () => {
        await asThePerson();
        const starting = hold();
        hosts.starting.team = starting.held;
        let press: ReturnType<typeof presses> | undefined;
        asTheDockHearsStarting = () => void ((asTheDockHearsStarting = undefined), (press = presses("sell")));
        const entered = enters("team");
        await theFrameHas("sell");
        await turns(5);
        // (THE FRAME HAS HANDED IT ON, to the link of a host that is not up: no host has it, and the dock was told nothing.)
        expect({ ...whereIs("sell"), ...press }).toEqual({ theFrameHandedItToAHostsLink: true, carriedOutByTheHostOf: [] });
        starting.letGo();
        hosts.starting.team = undefined;
        await entered;
        await onAHostOf("team");
        const facts = { ...press, carriedOutByTheHostOf: whereIs("sell").carriedOutByTheHostOf };
        expect(facts, "what the dock is told of a pressed call is what became of it").toEqual(whatBecameOfIt("sell", "team", facts));
        expect(facts.carriedOutByTheHostOf).toEqual(["team"]);
    });

    it("A CALL MADE OF THE PERSON'S HOST BEFORE THE MOVE, still under way there: the dock is told it ended with that host, and the role's host is not handed it", async () => {
        await asThePerson();
        const slow = told(carry.intent("shop", "slow", {}));
        await vi.waitFor(() => expect(handedTo("alice")).toContain("slow"));
        await enters("team");
        expect(await slow).toBe(ENDED);
        await onAHostOf("team");
        expect(handedTo("team")).not.toContain("slow");
    });
});

/** A state in words: "starting" (on no host) or a host's own number, and as which account; or that it is not live, and why. */
const stateWords = (state: NonNullable<NonNullable<Posted["payload"]>["state"]>) => (state.status === "stale" ? `not live: ${state.reason}` : `${state.session ? "a host's number" : '"starting"'} as ${state.user}`);
/** The states the dock heard on `channel` (its channel to the shop) from the `from`th message on. */
const heardFrom = (from: number, channel = SHOP) =>
    posted
        .slice(from)
        .filter((m) => m.channel === channel && m.payload?.kind === "state")
        .map((m) => stateWords(m.payload!.state!));
/** The frame's own answer to the dock's call `method`, as it posted it: undefined, it posted none. */
const theFrameAnswered = (method: string) => {
    const call = received.find((m) => m.action === "call" && m.method === method);
    const reply = call && posted.find((m) => m.channel === call.channel && m.payload?.kind === "reply" && m.payload.id === call.id)?.payload;
    return reply && (reply.ok ? "an answer" : `${reply.code}: ${reply.message}`);
};
/** The account the dock's call `method` named, as the frame received it: undefined, it named none (or the frame received no such call). */
const named = (method: string) => received.find((m) => m.action === "call" && m.method === method)?.as;

describe("TWO ACCOUNTS: the dock enters one role and then another, and the press is made as the first", () => {
    it("THE FRAME IS MAKING THE FIRST ROLE'S HOST when the press comes and when the second role is entered: what the dock is told of the press is what became of it", async () => {
        await asThePerson();
        const from = posted.length;
        const making = hold();
        asTheFrameSaysStarting = (as) => void (as === "team" && ((hosts.making = making.held), (asTheFrameSaysStarting = undefined)));
        let press: ReturnType<typeof presses> | undefined;
        asTheDockHearsStarting = (as) => void (as === "team" && ((asTheDockHearsStarting = undefined), (press = presses("first"))));
        const team = enters("team");
        await theFrameHas("first");
        await turns(5);
        const crew = enters("crew");
        await turns(10);
        // (Meanwhile: the frame holds the call, and it has not said "starting" as the second role: one move at a time.)
        expect({ ...whereIs("first"), ...press, theDockHeard: heardFrom(from) }).toEqual({ theFrameHandedItToAHostsLink: false, carriedOutByTheHostOf: [], theDockHeard: ['"starting" as team'] });
        making.letGo();
        hosts.making = undefined;
        await Promise.all([team, crew]);
        await onAHostOf("crew");
        const facts = { ...press, carriedOutByTheHostOf: whereIs("first").carriedOutByTheHostOf };
        expect(facts, `what the dock is told of a pressed call is what became of it (the dock heard: ${heardFrom(from).join("; ")})`).toEqual(whatBecameOfIt("first", "team", facts));
        // AS IT IS: the first role's host comes before the frame begins the second move, carries the press out and
        // answers; the dock is told that answer, and only then hears of the second role.
        expect({ ...facts, theDockHeard: heardFrom(from) }).toEqual({
            theDockWasTold: 'answered {"done":"first","by":"team"}',
            carriedOutByTheHostOf: ["team"],
            theDockHeard: ['"starting" as team', "a host's number as team", '"starting" as crew', "a host's number as crew"],
        });
    });

    it("THE FIRST ROLE'S HOST IS STILL STARTING when the press comes and when the second role is entered (\"starting\" as one, the press, \"starting\" as the other, the other's number): what the dock is told of the press is what became of it", async () => {
        await asThePerson();
        const from = posted.length;
        const starting = hold();
        hosts.starting.team = starting.held;
        let press: ReturnType<typeof presses> | undefined;
        asTheDockHearsStarting = (as) => void (as === "team" && ((asTheDockHearsStarting = undefined), (press = presses("second"))));
        await enters("team");
        await theFrameHas("second");
        await turns(5);
        // (Meanwhile: the frame has handed the call to the link of the first role's host, which is not up.)
        expect({ ...whereIs("second"), ...press }).toEqual({ theFrameHandedItToAHostsLink: true, carriedOutByTheHostOf: [] });
        await enters("crew");
        await onAHostOf("crew");
        // (The first role's host comes up at last, let go of before it had started.)
        starting.letGo();
        hosts.starting.team = undefined;
        await turns(10);
        const facts = { ...press, carriedOutByTheHostOf: whereIs("second").carriedOutByTheHostOf };
        expect(facts, `what the dock is told of a pressed call is what became of it (the dock heard: ${heardFrom(from).join("; ")})`).toEqual(whatBecameOfIt("second", "team", facts));
        // AS IT IS: the dock is told the press ended (the account told changed before any host had a number), and NO
        // HOST carries it out: the first role's host was let go of before it started, and what waited for it went
        // with it; the second role's host was never handed it.
        expect({ ...facts, theDockHeard: heardFrom(from) }).toEqual({
            theDockWasTold: ENDED,
            carriedOutByTheHostOf: [],
            theDockHeard: ['"starting" as team', '"starting" as crew', "a host's number as crew"],
        });
    });
});

describe("THE MESSAGES CROSS: the press is made before the dock has heard \"starting\", and the frame receives it after it began the move", () => {
    it("ONE ACCOUNT (pressed as the person, a role being entered): the call names the person, the frame refuses it for the role's host, no host carries it out, and the dock is told it ended", async () => {
        await asThePerson();
        const from = posted.length;
        const making = hold();
        let press: ReturnType<typeof presses> | undefined;
        // (As the frame says "starting", and before the dock has heard it: the person presses. The dock knows only the person's host.)
        asTheFrameSaysStarting = (as) => void (as === "team" && ((asTheFrameSaysStarting = undefined), (hosts.making = making.held), (press = presses("crossed"))));
        const entered = enters("team");
        await theFrameHas("crossed");
        await turns(5);
        making.letGo();
        hosts.making = undefined;
        await entered;
        await onAHostOf("team");
        const facts = { ...press, carriedOutByTheHostOf: whereIs("crossed").carriedOutByTheHostOf };
        expect(facts, `what the dock is told of a pressed call is what became of it (the dock heard: ${heardFrom(from).join("; ")})`).toEqual(whatBecameOfIt("crossed", "alice", facts));
        expect({ ...facts, itNamed: named("crossed"), theFrameAnswered: theFrameAnswered("crossed"), theDockHeard: heardFrom(from) }).toEqual({
            theDockWasTold: ENDED,
            carriedOutByTheHostOf: [],
            itNamed: "alice",
            theFrameAnswered: "another-account: this app is entered as team, not as alice: nothing was done",
            theDockHeard: ['"starting" as team', "a host's number as team"],
        });
    });

    it("TWO ACCOUNTS (pressed as the first role, the second being entered): the call names the first role, the frame refuses it for the second's host, no host carries it out, and the dock is told it ended", async () => {
        await asThePerson();
        await enters("team");
        await onAHostOf("team");
        const from = posted.length;
        const making = hold();
        let press: ReturnType<typeof presses> | undefined;
        asTheFrameSaysStarting = (as) => void (as === "crew" && ((asTheFrameSaysStarting = undefined), (hosts.making = making.held), (press = presses("crossed as the team"))));
        const entered = enters("crew");
        await theFrameHas("crossed as the team");
        await turns(5);
        making.letGo();
        hosts.making = undefined;
        await entered;
        await onAHostOf("crew");
        const facts = { ...press, carriedOutByTheHostOf: whereIs("crossed as the team").carriedOutByTheHostOf };
        expect(facts, `what the dock is told of a pressed call is what became of it (the dock heard: ${heardFrom(from).join("; ")})`).toEqual(whatBecameOfIt("crossed as the team", "team", facts));
        expect({ ...facts, itNamed: named("crossed as the team"), theFrameAnswered: theFrameAnswered("crossed as the team"), theDockHeard: heardFrom(from) }).toEqual({
            theDockWasTold: ENDED,
            carriedOutByTheHostOf: [],
            itNamed: "team",
            theFrameAnswered: "another-account: this app is entered as crew, not as team: nothing was done",
            theDockHeard: ['"starting" as crew', "a host's number as crew"],
        });
    });
});

const NOT_KNOWN = "the account in use is not known yet: nothing was done";
/**
 * ON A CHANNEL OF THE DOCK'S THAT IS NEW (to `app`'s plugin: listened to, and told nothing yet), a press and a read
 * are made now. `now()`: what became of each, and what the dock heard on that channel.
 */
const early = (app: string) => {
    const [buy, list] = [`early buy at the ${app}`, `early list at the ${app}`];
    carry.listen(app);
    const facts: { thePress?: string; theRead?: string } = {};
    void told(carry.intent(app, buy, {})).then((said) => void (facts.thePress = said));
    void told(carry.ask(app, list)).then((said) => void (facts.theRead = said));
    return {
        now: () => ({
            thePress: facts.thePress,
            thePressWasCarriedOutByTheHostOf: whereIs(buy).carriedOutByTheHostOf,
            theRead: facts.theRead,
            theReadWasCarriedOutByTheHostOf: whereIs(list).carriedOutByTheHostOf,
            // (Each call the frame received on that channel: the account it names, and whether it says a press.)
            theFrameReceived: received.filter((m) => m.channel === `dock/${app}` && m.action === "call").map((m) => `${m.method}: ${m.as === undefined ? "unnamed" : `as ${m.as}`}${m.intent ? ", a press" : ""}`),
            theDockHeard: heardFrom(0, `dock/${app}`),
        }),
    };
};
/** What became of a press made then, whatever else happened: it was not sent, the dock was told so, and no host carried it out. */
const NOT_SENT = { thePress: NOT_KNOWN, thePressWasCarriedOutByTheHostOf: [] };

describe("A CALL MADE BEFORE ITS CHANNEL'S FIRST STATE (the channel listened to, nothing told yet): no account can be named. A press is not sent; a read goes unnamed, and the host the channel is put on first answers it", () => {
    it("NO ROLE IS ENTERED MEANWHILE: the press is refused at once, before anything is heard; the read is carried out by the person's host", async () => {
        await asThePerson();
        const made = early("mart");
        await Promise.resolve();
        await Promise.resolve();
        expect(made.now()).toMatchObject({ thePress: NOT_KNOWN, theFrameReceived: [], theDockHeard: [] });
        await turns(30);
        expect(made.now()).toEqual({
            ...NOT_SENT,
            theRead: 'answered {"done":"early list at the mart","by":"alice"}',
            theReadWasCarriedOutByTheHostOf: ["alice"],
            theFrameReceived: ["early list at the mart: unnamed"],
            theDockHeard: ["a host's number as alice"],
        });
    });

    it("A ROLE IS ENTERED RIGHT AFTER: the read was the person's host's, which answers it before the channel moves", async () => {
        await asThePerson();
        const made = early("stall");
        await enters("team");
        await turns(30);
        expect(made.now()).toEqual({
            ...NOT_SENT,
            theRead: 'answered {"done":"early list at the stall","by":"alice"}',
            theReadWasCarriedOutByTheHostOf: ["alice"],
            theFrameReceived: ["early list at the stall: unnamed"],
            theDockHeard: ["a host's number as alice", '"starting" as team', "a host's number as team"],
        });
    });

    it("THE DOCK HAS JUST SAID A ROLE IS IN USE: the new channel is put on the role's host at once, and the read is that host's", async () => {
        await asThePerson();
        const entered = enters("team");
        const made = early("booth");
        await entered;
        await turns(30);
        expect(made.now()).toEqual({
            ...NOT_SENT,
            theRead: 'answered {"done":"early list at the booth","by":"team"}',
            theReadWasCarriedOutByTheHostOf: ["team"],
            theFrameReceived: ["early list at the booth: unnamed"],
            theDockHeard: ["a host's number as team"],
        });
    });

    it("MADE AS THE PERSON, AND THE CHANNEL IS PUT ON A ROLE'S HOST FIRST (the frame reads who is signed in for the new channel only after the dock said the role): the read is answered by the ROLE's host; a press sent then would have been carried out as the role", async () => {
        await asThePerson();
        const reading = hold();
        hosts.reading = reading.held;
        // (No role is in use, and the dock has said none.)
        const made = early("barrow");
        await turns(5);
        const entered = enters("team");
        await turns(10);
        // (Meanwhile the read waits: the frame has put the channel on no host yet, and has said nothing on it.)
        expect(made.now()).toMatchObject({ theRead: undefined, theReadWasCarriedOutByTheHostOf: [], theDockHeard: [] });
        reading.letGo();
        hosts.reading = undefined;
        await entered;
        await turns(30);
        expect(made.now()).toEqual({
            ...NOT_SENT,
            theRead: 'answered {"done":"early list at the barrow","by":"team"}',
            theReadWasCarriedOutByTheHostOf: ["team"],
            theFrameReceived: ["early list at the barrow: unnamed"],
            theDockHeard: ["a host's number as team"],
        });
    });

    it("THE HOST THE CHANNEL IS PUT ON FIRST NEVER COMES UP, and another account is entered: the read is carried out by no host, and the dock is told nothing of it (it waits out its time); the first state it hears ends nothing", async () => {
        await asThePerson();
        const starting = hold();
        hosts.starting.team = starting.held;
        await enters("team");
        await turns(5);
        const made = early("kiosk");
        await turns(10);
        expect(made.now()).toEqual({ ...NOT_SENT, theRead: undefined, theReadWasCarriedOutByTheHostOf: [], theFrameReceived: ["early list at the kiosk: unnamed"], theDockHeard: [] });
        await enters("crew");
        await onAHostOf("crew");
        starting.letGo();
        hosts.starting.team = undefined;
        await turns(20);
        expect(made.now()).toEqual({
            ...NOT_SENT,
            theRead: undefined,
            theReadWasCarriedOutByTheHostOf: [],
            theFrameReceived: ["early list at the kiosk: unnamed"],
            theDockHeard: ['"starting" as crew', "a host's number as crew"],
        });
    });
});

// (LAST IN THIS FILE: a page whose host could not start is on no host from then on, and the frame does not enter it again.)
describe("THE HOST A CHANNEL IS BEING MOVED TO CANNOT START: the frame says so, the carrier ends nothing itself, and each waiting call is told the frame's own answer", () => {
    it("a press made after \"starting\" as the role: the frame holds it, then answers it \"unavailable\"; no host carries it out, and the dock is told the frame's words", async () => {
        await asThePerson();
        const from = posted.length;
        hosts.failing = "wreck";
        let press: ReturnType<typeof presses> | undefined;
        asTheDockHearsStarting = (as) => void (as === "wreck" && ((asTheDockHearsStarting = undefined), (press = presses("to the wreck"))));
        await enters("wreck");
        await theFrameHas("to the wreck");
        await vi.waitFor(() => expect(press?.theDockWasTold).toBeDefined());
        expect({ ...press, ...whereIs("to the wreck"), itNamed: named("to the wreck"), theFrameAnswered: theFrameAnswered("to the wreck"), theDockHeard: heardFrom(from) }).toEqual({
            theDockWasTold: "the host could not start",
            theFrameHandedItToAHostsLink: false,
            carriedOutByTheHostOf: [],
            itNamed: "wreck",
            theFrameAnswered: "unavailable: the host could not start",
            theDockHeard: ['"starting" as wreck', "not live: the host could not start: no room"],
        });
        hosts.failing = undefined;
    });
});
