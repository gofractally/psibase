// THE DOCK'S CARRIER AND THE PAGE LIBRARY END THE SAME CALLS: both real, given the same states, compared.
//
// An app's page asks its plugin through the page library (common-lib client-plugin.ts); the dock asks an app's plugin
// through its carrier (carry.ts), on a channel of its own. One supervisor tells both the same states, and what a
// state ends must be the same for both (carry.ts `sessionOver` says it is the library's rule). Here each is told one
// sequence of states with a call opened before every state, and what each ended, and at which state, is compared:
// so that the two cannot drift apart unseen.
//
// (The library is the page's own, made for a browser. It is given here the little of a window and a document that it
// touches when it connects: an address, the message listener, and the frame element it makes. Nothing of it is
// changed or copied.)
import { afterEach, describe, expect, it, vi } from "vitest";

import { MESSAGE, carrier } from "./carry";
import { SESSION_ENDED } from "./roles-core";

type Told = readonly [session: number, user: string];
const turn = () => new Promise((r) => setTimeout(r, 0));
const stateOf = ([session, user]: Told) => ({ kind: "state", state: { status: session ? "live" : "starting", reason: "", user, service: "shop", session } }) as const;

/** The page library on a page of its own, and its frame's side: what a state told to it ended. */
const library = async () => {
    vi.resetModules();
    const posted: { channel: string; action: string; id?: number }[] = [];
    const frame = { postMessage: (message: (typeof posted)[number]) => void posted.push(message) };
    const hears: ((event: unknown) => void)[] = [];
    const element = { id: "", src: "", style: {}, dataset: {}, contentWindow: frame, addEventListener: () => undefined, remove: () => undefined };
    const page: Record<string, unknown> = {
        crypto: globalThis.crypto,
        location: new URL("https://shop.net.example:8443/"),
        addEventListener: (type: string, handler: (event: unknown) => void) => void (type === "message" && hears.push(handler)),
        removeEventListener: (_type: string, handler: (event: unknown) => void) => void (hears.includes(handler) && hears.splice(hears.indexOf(handler), 1)),
    };
    page.parent = page.top = page;
    vi.stubGlobal("window", page);
    vi.stubGlobal("document", { getElementById: () => null, createElement: () => element, body: { appendChild: () => undefined } });
    const { clientPlugin } = await import("../../../CommonApi/common/packages/common-lib/src/client-plugin");
    const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, buildClientPluginMessage } = await import("../../../CommonApi/common/packages/common-lib/src/messaging/client-plugin");
    const plugin = clientPlugin();
    const origin = new URL(element.src).origin;
    const say = (data: unknown) => [...hears].forEach((hear) => hear({ data, origin, source: frame }));
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: [] });
    for (let i = 0; i < 50 && posted.length === 0; ++i) await turn();
    const channel = posted[0].channel;
    return {
        calls: () => plugin.call("buy", {}).then(() => "answered", (error: { code?: string }) => (error.code === "session-ended" ? "ended" : `failed: ${error.code}`)), // prettier-ignore
        says: (told: Told) => say(buildClientPluginMessage(channel, stateOf(told) as never)),
    };
};
/** The dock's carrier, signed in as alice (`team` and `crew` are roles the dock itself entered), and its channel to the shop's plugin. */
const carriers: ReturnType<typeof carrier>[] = [];
const dock = () => {
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: () => undefined,
        tell: () => undefined,
        who: () => "alice",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
        onStack: (account) => account === "team" || account === "crew",
    });
    carriers.push(carry);
    return {
        // (WITH A PRESS BEHIND IT, all but the one made before the channel's first state: that one reads. A press is not
        // sent then, which is the carrier's own and no rule of the library's: carry.ts `asked`.)
        calls: (told: boolean) => (told ? carry.intent("shop", "buy", {}) : carry.ask("shop", "buy", {})).then(() => "answered", (why: Error) => (why.message === SESSION_ENDED ? "ended" : `failed: ${why.message}`)), // prettier-ignore
        says: (told: Told) => carry.back({ type: MESSAGE, channel: "dock/shop", payload: stateOf(told) }),
    };
};
afterEach(() => {
    carriers.splice(0).forEach((carry) => carry.forgetOwn());
    vi.unstubAllGlobals();
});

/**
 * A call is opened before each state of `states`, and one after the last; none is answered. WHAT BECAME OF EACH, in
 * the order opened: the number of the state that ended it (the first state is 1), or 0 where none did.
 */
const endedAt = async (side: { calls(told: boolean): Promise<string>; says(told: Told): void }, states: readonly Told[]) => {
    const at: number[] = [];
    let now = 0;
    const opens = (n: number) => void ((at[n] = 0), side.calls(n > 0).then((how) => void (how === "ended" ? (at[n] = now) : (at[n] = -1))));
    for (const [n, told] of states.entries()) {
        opens(n);
        await turn();
        now = n + 1;
        side.says(told);
        await turn();
    }
    opens(states.length);
    await turn();
    return at;
};

const ALICE = "alice";
const SEQUENCES: Record<string, { states: readonly Told[]; ended: number[] }> = {
    "one move (a role entered)": { states: [[41, ALICE], [0, "team"], [42, "team"]], ended: [2, 2, 0, 0] },
    "two moves (entered, and left again)": { states: [[41, ALICE], [0, "team"], [42, "team"], [0, ALICE], [43, ALICE]], ended: [2, 2, 4, 4, 0, 0] },
    "two moves, the host between them saying nothing": { states: [[41, ALICE], [0, "team"], [0, ALICE], [43, ALICE]], ended: [2, 2, 3, 0, 0] },
    "the host of one account started again": { states: [[41, ALICE], [0, ALICE], [42, ALICE]], ended: [2, 2, 0, 0] },
    '"starting" twice as one account': { states: [[41, ALICE], [0, "team"], [0, "team"], [42, "team"]], ended: [2, 2, 0, 0, 0] },
    '"starting" as one account, then as another': { states: [[41, ALICE], [0, "team"], [0, "crew"], [43, "crew"]], ended: [2, 2, 3, 0, 0] },
    "a number, then the same number": { states: [[41, ALICE], [41, ALICE], [41, ALICE]], ended: [0, 0, 0, 0] },
    "a number, then another with no \"starting\" between": { states: [[41, ALICE], [42, ALICE]], ended: [2, 2, 0] },
    "the first state of all is \"starting\"": { states: [[0, ALICE], [41, ALICE], [0, "team"]], ended: [3, 3, 3, 0] },
}; // prettier-ignore

describe("the dock's carrier ends the calls the page library ends, at the same states", () => {
    for (const [name, { states, ended }] of Object.entries(SEQUENCES))
        it(`${name}: ${states.map(([session, user]) => `${session || '"starting"'} as ${user}`).join(", ")}`, async () => {
            const byTheLibrary = await endedAt(await library(), states);
            const byTheCarrier = await endedAt(dock(), states);
            // (What the library does is written out, so that "the same" is never "neither did anything".)
            expect(byTheLibrary).toEqual(ended);
            expect(byTheCarrier).toEqual(byTheLibrary);
        });
});
