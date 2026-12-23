// THE PROOF OF A FAULT, RED ON PURPOSE: A CALL THE DOCK IS TOLD ENDED IS HANDED TO THE NEXT HOST ALL THE SAME.
//
// Two real halves, joined as a browser joins them: the dock's carrier (Home ui/src/carry.ts), which posts to the
// supervisor's frame and hears what the frame posts back; and the supervisor's frame (./frame.ts) with its real
// link to a host (./remote.ts), which holds a page's request while the page is between two hosts and hands it to
// the host the page is entered on next. (The hosts are stand-ins that record what they were handed and answer it.
// What one window posts to the other is delivered later, in the order posted, as a browser delivers it.)
//
// When a role is entered the dock's channel to an app's plugin moves to the role's host. The dock hears of it in two
// states: "starting" on no host (session 0), said by the frame; then the role's host's own, said by that host when
// it is up. A call the dock makes BETWEEN those two:
//   - is handed to the role's host, which carries it out and answers: by the frame, which holds it while the page is
//     on no host (frame.ts: a request waits for `entering`), or, once the page is on the role's host and that host
//     is still starting, by the link to it, where it waits its turn (remote.ts);
//   - is ended by the carrier at the role's host's first state, with "the session ended" (carry.ts: every state of
//     another session ends the asks), and the answer that follows finds nobody.
// For a call that only reads that is a read asked twice. For a call WITH A PRESS BEHIND IT the person is told it was
// not done, and it is done. What a person is told must be what happened.
//
// THE MOMENT IS HELD OPEN HERE, NOT MET BY LUCK, in each of its two halves: the frame's making of the role's host
// waits until the test lets it (the page is on no host meanwhile); or the role's host itself does not start until
// the test lets it (the page is on it, and it has said nothing).
import { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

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
    /** While set, A ROLE'S HOST does not start before it (the page is on it already). */
    starting: undefined as Promise<void> | undefined,
    /** The methods of the calls the frame handed to a host's link, in order. */
    linked: [] as string[],
}));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
// (What a host is made of. A ROLE'S host waits here while a test holds it: the time a real host takes to start.)
vi.mock("./deps", () => ({
    makeDeps: async (given: { told?: string }) => {
        if (given.told) await hosts.starting;
        return given;
    },
}));
// (The frame's link to a host is the real one; what the frame hands to it is noted.)
vi.mock("./remote", async (original) => {
    const real = await original<typeof import("./remote")>();
    return {
        ...real,
        remoteHost: (...given: Parameters<typeof real.remoteHost>) => {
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
vi.mock("./session-reader", () => ({ readSession: async () => ({ ok: false, why: "not read in this test" }) }));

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
type Posted = { channel?: string; payload?: { kind?: string; id?: number; ok?: boolean; state?: { status?: string; session?: number } } };
const isStarting = (m: Posted) => m.channel === SHOP && m.payload?.kind === "state" && m.payload.state?.status === "starting" && m.payload.state.session === 0;
/** What the frame posted to the dock's window, in the order the dock heard it. */
const posted: Posted[] = [];
/** What the dock posted to the frame, in the order the frame received it. */
const received: { channel?: string; action?: string; method?: string; id?: number }[] = [];
/** What a test does the moment THE FRAME SAYS the dock's channel to the shop is "starting" on no host (in the frame's own turn). */
let asTheFrameSaysStarting: (() => void) | undefined;
/** What the dock does the moment IT HEARS that: set by a test. */
let asTheDockHearsStarting: (() => void) | undefined;
let carry: ReturnType<typeof carrier>;
/** THE DOCK'S TOP PAGE: this frame's parent, and the top window. What the frame posts to it, the carrier hears. */
const dockWindow = {
    postMessage: (message: Posted) => {
        if (isStarting(message)) asTheFrameSaysStarting?.();
        later(() => {
            posted.push(message);
            // (Before the dock's page has its carrier nothing hears.)
            carry?.back(message);
            if (isStarting(message)) asTheDockHearsStarting?.();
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
            // (The chain, for a role: alice's own sign-in service, and the account `team`, whose own is `guild` and says alice may approve.)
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
        // (`team` is the role the dock itself entered: a host that runs as it runs for alice.)
        onStack: (account: string) => account === "team",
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
const enterTheTeam = () => carry.roles("roles-use", "alice", { account: "team", stack: ["team"] });
/** The dock says no role is in use: the channel is on a host of the person's again, and that host has said so. */
const asThePerson = async () => {
    await carry.roles("roles-use", "alice", {});
    await vi.waitFor(() => expect(stateNow()?.status).toBe("live"));
    await turns(5);
};

/**
 * THE PERSON PRESSES (`method`, a call that may do more than read: the carrier's `intent`) the moment the dock hears
 * "starting", with the role's host held by `hold` until then and for a while after. What came of it: the facts.
 */
const pressedBetween = async (method: string, hold: "the frame's making of the role's host" | "the role's host's own start") => {
    let letGo = () => {};
    const held = new Promise<void>((r) => (letGo = r));
    // (The frame's making is held from the moment the frame says "starting": what it read before that is not held.)
    if (hold === "the role's host's own start") hosts.starting = held;
    else asTheFrameSaysStarting = () => void ((hosts.making = held), (asTheFrameSaysStarting = undefined));
    let theDockWasTold: string | undefined;
    let pressed: Promise<void> | undefined;
    asTheDockHearsStarting = () => {
        asTheDockHearsStarting = undefined;
        pressed = told(carry.intent("shop", method, { what: "one" })).then((said) => void (theDockWasTold = said));
    };
    // The dock says the role in use, on its own channel; the frame confirms it and moves every page.
    const entered = enterTheTeam();
    await vi.waitFor(() => expect(received.some((m) => m.channel === SHOP && m.action === "call" && m.method === method)).toBe(true));
    await turns(5);
    // WHERE THE CALL IS MEANWHILE, and that nobody has said anything of it.
    const meanwhile = { theFrameHandedItToAHostsLink: hosts.linked.includes(method), aHostWasHandedIt: made().some((h) => h.calls.some((c) => c.method === method)), theDockWasTold };
    // THE ROLE'S HOST COMES.
    letGo();
    hosts.making = hosts.starting = undefined;
    await entered;
    await pressed;
    await vi.waitFor(() => expect(stateNow()).toMatchObject({ status: "live" }));
    await turns(5);
    const call = made()
        .filter((h) => h.as === "team")
        .flatMap((h) => h.calls)
        .find((c) => c.method === method);
    return {
        meanwhile,
        // THE FACTS, SIDE BY SIDE: what the dock was told; whether the role's host was handed the call and carried
        // it out; whether that host's answer was posted to the dock's window.
        facts: {
            theDockWasTold,
            theRolesHostCarriedItOut: call !== undefined,
            itsAnswerWasPostedToTheDock: call !== undefined && posted.some((m) => m.channel === SHOP && m.payload?.kind === "reply" && m.payload.id === call.id && m.payload.ok === true),
        },
    };
};
/**
 * WHAT THE DOCK IS TOLD OF A PRESSED CALL IS WHAT BECAME OF IT. Carried out: the dock is told the host's answer. Not
 * carried out: the dock is told so, in whatever words. Never "it ended" of a call that was carried out.
 */
const whatBecameOfIt = (method: string, facts: { theRolesHostCarriedItOut: boolean }) =>
    facts.theRolesHostCarriedItOut
        ? { theDockWasTold: `answered {"done":"${method}","by":"team"}`, theRolesHostCarriedItOut: true, itsAnswerWasPostedToTheDock: true }
        : { theDockWasTold: expect.not.stringMatching(/^answered /), theRolesHostCarriedItOut: false, itsAnswerWasPostedToTheDock: false };

describe("a role is entered: the dock's channel to an app's plugin moves from the person's host to the role's", () => {
    it("THE CHANNEL AS IT IS BEFORE: a call is handed to the person's host, and the dock is told its answer", async () => {
        expect(await told(carry.ask("shop", "list"))).toBe('answered {"done":"list","by":"alice"}');
        expect(handedTo("alice")).toEqual(["list"]);
    });

    it("A CALL WITH A PRESS BEHIND IT, MADE WHILE THE PAGE IS ON NO HOST (the frame holds it): what the dock is told of it is what became of it", async () => {
        const { meanwhile, facts } = await pressedBetween("buy", "the frame's making of the role's host");
        // (THE FRAME HOLDS IT: handed to no host's link, to no host, and the dock told nothing.)
        expect(meanwhile).toEqual({ theFrameHandedItToAHostsLink: false, aHostWasHandedIt: false, theDockWasTold: undefined });
        expect(facts, "what the dock is told of a pressed call is what became of it").toEqual(whatBecameOfIt("buy", facts));
    });

    it("A CALL WITH A PRESS BEHIND IT, MADE WHILE THE ROLE'S HOST IS STILL STARTING (the page is on it; it has said nothing): what the dock is told of it is what became of it", async () => {
        await asThePerson();
        const { meanwhile, facts } = await pressedBetween("sell", "the role's host's own start");
        // (THE FRAME HAS HANDED IT ON, to the link of a host that is not up: no host has it, and the dock was told nothing.)
        expect(meanwhile).toEqual({ theFrameHandedItToAHostsLink: true, aHostWasHandedIt: false, theDockWasTold: undefined });
        expect(facts, "what the dock is told of a pressed call is what became of it").toEqual(whatBecameOfIt("sell", facts));
    });

    it("A CALL MADE OF THE PERSON'S HOST BEFORE THE MOVE, still under way there: the dock is told it ended with that host, and the role's host is not handed it", async () => {
        await asThePerson();
        const slow = told(carry.intent("shop", "slow", {}));
        await vi.waitFor(() => expect(handedTo("alice")).toContain("slow"));
        await enterTheTeam();
        expect(await slow).toBe(ENDED);
        await turns(5);
        expect(handedTo("team")).not.toContain("slow");
    });
});
