// AFTER A ROLE'S HOST COULD NOT BE MADE, THE DOCK'S CHANNEL TO AN APP'S PLUGIN IS PUT ON A HOST AGAIN AT THE NEXT
// MOVE.
//
// Two real halves, joined as a browser joins them: the dock's carrier (Home ui/src/carry.ts), which posts to the
// supervisor's frame and hears what the frame posts back; and the supervisor's frame (./frame.ts) with its real set
// of hosts and its real link to a host (./remote.ts). (The hosts are stand-ins that record what they were handed and
// answer it. What one window posts to the other is delivered later, in the order posted, as a browser delivers it.)
//
// When a role is entered the frame moves the dock's channel to an app's plugin to the role's host: it takes the page
// off the host it is on, says "starting", and makes the role's host. WHERE THAT HOST CANNOT BE MADE the frame says
// so once ("the host could not start") and answers what waited "unavailable". The page is on no host from then on.
//
// A PAGE ON NO HOST IS NOT WHERE IT BELONGS (frame.ts `changed`): whenever the frame reads again who is in front
// (the dock says the role in use, or none; the store of the page's app changed), such a page is entered again as any
// page that follows another account: "starting", then the host's own state where the host can be made by now, or
// "the host could not start" once more where it still cannot. A page that IS on the host of the account in front is
// left there: nothing is said to it and no host is made.
//
// (The tests follow one another on one frame and one channel, as a person's moves do.)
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
    /** While set: the account whose host CANNOT BE MADE. */
    failing: undefined as string | undefined,
}));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: object) => given }));
// (The frame's link to a host is the real one. A host that cannot be made, while a test says so: the frame's own making of it fails.)
vi.mock("./remote", async (original) => {
    const real = await original<typeof import("./remote")>();
    return {
        ...real,
        remoteHost: (...given: Parameters<typeof real.remoteHost>) => {
            if (hosts.failing !== undefined && (given[1] as { told?: string }).told === hosts.failing) throw new Error("no room");
            return real.remoteHost(...given);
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
        /** A call handed to this host: its plugin carries it out and answers. */
        call(channel: Channel, id: number, method: string) {
            this.seen.calls.push({ app: channel.app, id, method });
            channel.send({ kind: "reply", id, ok: true, json: JSON.stringify({ done: method, by: this.seen.as }) } as never);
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
const made = () => hosts.made as Seen[];

/** A window's `postMessage` arrives later, as a task of its own, in the order posted. */
const later = (deliver: () => void) => void setTimeout(deliver, 0);
const turns = async (n: number) => {
    for (let i = 0; i < n; ++i) await new Promise((r) => setTimeout(r, 0));
};
type Posted = { channel?: string; payload?: { kind?: string; id?: number; ok?: boolean; code?: string; message?: string; state?: { status?: string; reason?: string; session?: number; user?: string } } };
/** What the frame posted to the dock's window, in the order the dock heard it. */
const posted: Posted[] = [];
/** What the dock posted to the frame, in the order the frame received it. */
const received: { channel?: string; action?: string; method?: string; id?: number }[] = [];
let carry: ReturnType<typeof carrier>;
/** THE DOCK'S TOP PAGE: this frame's parent, and the top window. What the frame posts to it, the carrier hears. */
const dockWindow = {
    postMessage: (message: Posted) =>
        later(() => {
            posted.push(message);
            // (Before the dock's page has its carrier nothing hears.)
            carry?.back(message);
        }),
} as unknown as Window;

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
            // (The chain, for a role: alice's own sign-in service; and the account `team`, whose own service is `guild` and says alice may approve.)
            rolesAuthOf: async () => "auth-sig",
            rolesLevel: async () => ({ service: "guild", level: "approve" }),
        } as never,
        Promise.resolve("c0ffee"),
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
        // (`team` is a role the dock itself entered: a host that runs as it runs for alice.)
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
/** A state in words: "starting" (on no host) or a host's own number, and as which account; or that it is not live, and why. */
const stateWords = (state: NonNullable<NonNullable<Posted["payload"]>["state"]>) => (state.status === "stale" ? `not live: ${state.reason}` : `${state.session ? "a host's number" : '"starting"'} as ${state.user}`);
/** The states the dock heard on its channel to the shop from the `from`th message on. */
const heardFrom = (from: number) =>
    posted
        .slice(from)
        .filter((m) => m.channel === SHOP && m.payload?.kind === "state")
        .map((m) => stateWords(m.payload!.state!));
/** The state the dock heard last on its channel to the shop, in words. */
const theChannelIs = () => heardFrom(0).at(-1);
/** The dock says the role in use (none: the person), on its own channel; the frame confirms it and moves every page. */
const uses = (account?: string) => carry.roles("roles-use", "alice", account ? { account, stack: [account] } : {});
/** The dock asks the shop's plugin something now. WHAT BECAME OF IT: what the dock was told, which hosts carried it out, and the frame's own answer where it gave one. */
const asks = async (method: string) => {
    const said = await told(carry.ask("shop", method));
    const call = received.find((m) => m.channel === SHOP && m.action === "call" && m.method === method);
    const reply = call && posted.find((m) => m.channel === SHOP && m.payload?.kind === "reply" && m.payload.id === call.id)?.payload;
    return {
        theDockWasTold: said,
        carriedOutByTheHostOf: made()
            .filter((h) => h.calls.some((c) => c.method === method))
            .map((h) => h.as),
        ...(reply && !reply.ok ? { theFrameAnswered: `${reply.code}: ${reply.message}` } : {}),
    };
};
const COULD_NOT_START = "not live: the host could not start: no room";
/**
 * THE ROLE'S HOST COULD NOT BE MADE, from wherever the test before left the channel: the person is in use, then the
 * role is entered while its host cannot be made. The channel is on no host, the role is in use, and the host still
 * cannot be made. Returns where what the dock hears from here on begins.
 */
const theRolesHostCouldNotBeMade = async () => {
    hosts.failing = undefined;
    await uses();
    await turns(30);
    const from = posted.length;
    hosts.failing = "team";
    await uses("team");
    await vi.waitFor(() => expect(heardFrom(from).at(-1)).toBe(COULD_NOT_START));
    return posted.length;
};
/** THE STORE CHANGED (another document of this origin wrote, or everything was removed): what the browser tells the frame's document. */
const theStoreChanged = () => {
    const event = new StorageEvent("storage", { key: null });
    Object.defineProperty(event, "storageArea", { configurable: true, value: window.localStorage });
    window.dispatchEvent(event);
};

describe("after a role's host could not be made, the dock's channel to an app's plugin", () => {
    it("WHERE THE ROLE'S HOST CANNOT BE MADE: the frame says \"starting\" as the role, then that the host could not start; a call made then is answered \"unavailable\" by the frame and carried out by no host", async () => {
        expect(await asks("list")).toEqual({ theDockWasTold: 'answered {"done":"list","by":"alice"}', carriedOutByTheHostOf: ["alice"] });
        const from = posted.length;
        hosts.failing = "team";
        await uses("team");
        await vi.waitFor(() => expect(theChannelIs()).toMatch(/^not live/));
        expect(heardFrom(from)).toEqual(['"starting" as team', COULD_NOT_START]);
        expect(await asks("in the role, no host")).toEqual({ theDockWasTold: "the host could not start", carriedOutByTheHostOf: [], theFrameAnswered: "unavailable: the host could not start" });
    });

    it("THE PERSON IS IN USE AGAIN (the role is left; the person's host is up): the channel is put on the person's host, which says so and carries out what the dock asks", async () => {
        const from = posted.length;
        await uses();
        await turns(30);
        const read = await asks("as the person again");
        expect({ theDockHeard: heardFrom(from), ...read }).toEqual({
            theDockHeard: ['"starting" as alice', "a host's number as alice"],
            theDockWasTold: 'answered {"done":"as the person again","by":"alice"}',
            carriedOutByTheHostOf: ["alice"],
        });
    });

    it("THE ROLE IS ENTERED AGAIN, AND ITS HOST CAN BE MADE NOW: the channel is put on the role's host, which says so and carries out what the dock asks", async () => {
        hosts.failing = undefined;
        // (A PAGE THAT IS WHERE IT BELONGS IS LEFT THERE: the person is in use and the channel is on the person's
        // host; the dock says "no role" once more. Nothing is said on the channel and no host is made.)
        const before = { from: posted.length, hosts: made().length };
        await uses();
        await turns(30);
        expect({ theDockHeard: heardFrom(before.from), hostsMade: made().length - before.hosts }).toEqual({ theDockHeard: [], hostsMade: 0 });
        const from = posted.length;
        await uses("team");
        await turns(30);
        const read = await asks("as the role again");
        expect({ theDockHeard: heardFrom(from), ...read }).toEqual({
            theDockHeard: ['"starting" as team', "a host's number as team"],
            theDockWasTold: 'answered {"done":"as the role again","by":"team"}',
            carriedOutByTheHostOf: ["team"],
        });
    });

    it("A CHANNEL THE DOCK CLOSES AND OPENS AGAIN is put on the host of the account in use, as before", async () => {
        // (Whatever the tests before made of it: the role is in use, and its host can be made.)
        hosts.failing = undefined;
        await uses("team");
        await turns(30);
        carry.forgetOwn();
        const from = posted.length;
        const read = await asks("on a channel opened anew");
        expect({ theDockHeard: heardFrom(from), ...read }).toEqual({
            theDockHeard: ["a host's number as team"],
            theDockWasTold: 'answered {"done":"on a channel opened anew","by":"team"}',
            carriedOutByTheHostOf: ["team"],
        });
    });

    it("THE DOCK SAYS THE SAME ROLE AGAIN (nobody left it) once its host can be made: the channel is put on the role's host straight from no host", async () => {
        const from = await theRolesHostCouldNotBeMade();
        hosts.failing = undefined;
        await uses("team");
        await turns(30);
        const read = await asks("the same role, said again");
        expect({ theDockHeard: heardFrom(from), ...read }).toEqual({
            theDockHeard: ['"starting" as team', "a host's number as team"],
            theDockWasTold: 'answered {"done":"the same role, said again","by":"team"}',
            carriedOutByTheHostOf: ["team"],
        });
    });

    it("THE STORE OF THE PAGE'S APP CHANGES while the role stays in use: the channel is entered again each time; \"could not start\" once more while the host cannot be made, the role's host once it can", async () => {
        const from = await theRolesHostCouldNotBeMade();
        theStoreChanged();
        await vi.waitFor(() => expect(heardFrom(from)).toHaveLength(2));
        await turns(30);
        const still = await asks("the store changed, still no host");
        expect({ theDockHeard: heardFrom(from), ...still }).toEqual({
            theDockHeard: ['"starting" as team', COULD_NOT_START],
            theDockWasTold: "the host could not start",
            carriedOutByTheHostOf: [],
            theFrameAnswered: "unavailable: the host could not start",
        });
        hosts.failing = undefined;
        const then = posted.length;
        theStoreChanged();
        await vi.waitFor(() => expect(heardFrom(then)).toHaveLength(2));
        await turns(30);
        const read = await asks("the store changed, the host is made");
        expect({ theDockHeard: heardFrom(then), ...read }).toEqual({
            theDockHeard: ['"starting" as team', "a host's number as team"],
            theDockWasTold: 'answered {"done":"the store changed, the host is made","by":"team"}',
            carriedOutByTheHostOf: ["team"],
        });
    });
});
