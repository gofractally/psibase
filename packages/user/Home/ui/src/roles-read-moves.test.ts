// THE ROLES SECTION'S READ UNDER MOVES OF HOST: the dock's carrier (carry.ts) and the read as main.ts makes it
// (roles-core.ts `rolesAsked` over `readThrough`), together, with the states a supervisor tells.
//
// Seen on a node (e2e/roles.mjs, step h, one run in twenty): Home loaded afresh three accounts deep, "Return to"
// pressed at once, and the menu said "Shared accounts could not be read." No host had failed and no plugin had
// answered an error. What had happened to the dock's channel to the registry is TWO MOVES OF HOST, one after the
// other: the load's own confirming of the stack that was kept, and the press. Each move is told as states of
// another session ("starting" on no host, then the next host's number), and each such state ends what was asked.
//
// A read is asked of whoever is there. A host that went before it answered has not answered it: the host that is
// there afterwards is asked, however many hosts went in between. One asking for each state that ended the one
// before, none without one, and none once the account in use is another.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { MESSAGE, carrier } from "./carry";
import { COULD_NOT_ASK, SESSION_ENDED, readThrough, rolesAsked } from "./roles-core";

const REGISTRY = "roles";
const CHANNEL = `dock/${REGISTRY}`;
type Row = { account: string };
/** What the dock does about a thing it was told, it does in its promises' turns: before the next thing a supervisor says. */
const turn = () => new Promise((r) => setTimeout(r, 0));

/** The dock's carrier, and the Roles section's read of an account's roles through it: the registry's plugin, called on the dock's channel to it. */
const made = () => {
    const posted: Record<string, unknown>[] = [];
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: () => undefined,
        who: () => "alice",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
    });
    /** The account in use, as the page knows it: the read is wanted for as long as it is the one that was asked about. */
    let inUse = "team";
    /** Why the section turned to "could not be read", each time it was told. */
    const unread: string[] = [];
    const rows = rolesAsked<Row>(
        (of) =>
            readThrough(
                () => carry.ask(REGISTRY, "roles_of", { who: of }) as Promise<readonly Row[]>,
                () => inUse === of,
            ),
        () => undefined,
        (of, why) => void unread.push(`${of}: ${why}`),
    );
    /** The supervisor's word on that channel: the state of the host it is on, with its session's number (0: "starting", on no host yet). */
    const state = async (session: number, status: "starting" | "live" = "starting") => {
        carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "state", state: { status, reason: "", user: "alice", service: REGISTRY, session } } });
        await turn();
    };
    /** The ids of the calls of `roles_of` the dock has posted, oldest first. */
    const calls = () => posted.filter((m) => m.action === "call" && m.method === "roles_of").map((m) => m.id as number);
    const reply = async (answer: object) => {
        carry.back({ type: MESSAGE, channel: CHANNEL, payload: { kind: "reply", id: calls()[calls().length - 1], ...answer } });
        await turn();
    };
    return {
        rows,
        state,
        calls,
        unread,
        /** The host that is there answers the call posted last. */
        answered: (list: Row[]) => reply({ ok: true, json: JSON.stringify(list) }),
        /** The host that is there answers the call posted last, with a failure in its own words. */
        refused: (words: string) => reply({ ok: false, source: "plugin", message: words }),
        /** The person entered another account: the page lets go of what it asked for the one before (main.ts). */
        another: (account: string) => {
            inUse = account;
            rows.forget();
        },
    };
};
const TEAMS = [{ account: "hold" }, { account: "union" }];

describe("the Roles section's read, with the host of the dock's channel moving under it", () => {
    it("ONE MOVE (a role entered or left): the host that is there afterwards is asked, and its answer is the section's", async () => {
        const h = made();
        void h.rows.read("team");
        await h.state(41, "live");
        await h.state(0);
        await h.state(42);
        await h.state(42, "live");
        await h.answered(TEAMS);
        expect(h.rows.known("team")).toEqual({ answer: TEAMS });
        expect(h.unread).toEqual([]);
    });

    it("TWO MOVES before any host answered (the load's own confirming of the kept stack, then the person's \"Return to\"): the host that is there after both is asked, and its answer is the section's", async () => {
        const h = made();
        void h.rows.read("team");
        await h.state(41, "live");
        await h.state(0);
        await h.state(42);
        await h.state(0);
        await h.state(43);
        await h.state(43, "live");
        await h.answered(TEAMS);
        expect(h.rows.known("team")).toEqual({ answer: TEAMS });
        expect(h.unread).toEqual([]);
    });

    it("TWO MOVES, the host between them saying nothing before the second (as a node told it: \"starting\", \"starting\", then the last host's number)", async () => {
        const h = made();
        void h.rows.read("team");
        await h.state(41, "live");
        await h.state(0);
        await h.state(0);
        await h.state(43);
        await h.state(43, "live");
        await h.answered(TEAMS);
        expect(h.rows.known("team")).toEqual({ answer: TEAMS });
        expect(h.unread).toEqual([]);
    });

    it("ONE ASKING FOR EACH STATE THAT ENDED THE ONE BEFORE, AND NONE WITHOUT ONE: turns that pass, and a state of the same session, ask nothing", async () => {
        const h = made();
        void h.rows.read("team");
        const asked = [h.calls().length];
        // (Nothing is said: nothing more is asked, however many turns pass.)
        for (let i = 0; i < 5; ++i) await turn();
        asked.push(h.calls().length);
        for (const [session, status] of [[41, "live"], [41, "live"], [0, "starting"], [42, "starting"], [42, "live"], [0, "starting"], [43, "starting"], [43, "live"]] as const) {
            await h.state(session, status);
            for (let i = 0; i < 5; ++i) await turn();
            asked.push(h.calls().length);
        }
        //            asked  turns  41  41  0  42  42  0  43  43
        expect(asked).toEqual([1, 1, 1, 1, 2, 3, 3, 4, 5, 5]);
        // (Each call has its own number: none was posted twice.)
        expect(new Set(h.calls()).size).toBe(5);
    });

    it("A FAILURE THAT A HOST ANSWERED is the section's at once, moves or none: nothing is asked again for it, and why is told", async () => {
        const h = made();
        void h.rows.read("team");
        await h.state(41, "live");
        await h.state(0);
        await h.state(42);
        const asked = h.calls().length;
        await h.refused("the registry could not be read");
        expect(h.calls().length).toBe(asked);
        expect(h.rows.known("team")).toBe(COULD_NOT_ASK);
        expect(h.unread).toEqual(["team: the registry could not be read"]);
        // (And a host that comes after is not asked for it.)
        await h.state(0);
        await h.state(43);
        expect(h.calls().length).toBe(asked);
    });

    it("THE ACCOUNT IN USE IS ANOTHER before any host answered: the host that comes is not asked for the account before, and nothing is said of it", async () => {
        const h = made();
        void h.rows.read("team");
        await h.state(41, "live");
        h.another("alice");
        await h.state(0);
        await h.state(42);
        await h.state(42, "live");
        expect(h.calls().length).toBe(1);
        expect(h.rows.known("team")).toBeUndefined();
        expect(h.unread).toEqual([]);
    });

    it("NOT WANTED ANY MORE, and the page has not let go of it: the move that ended it is its failure, the host that comes is not asked, and why is told", async () => {
        const h = made();
        // ("hold" is not the account in use here: its read is not wanted.)
        void h.rows.read("hold");
        await h.state(41, "live");
        await h.state(0);
        await h.state(42);
        await h.state(42, "live");
        expect(h.calls().length).toBe(1);
        expect(h.rows.known("hold")).toBe(COULD_NOT_ASK);
        expect(h.unread).toEqual([`hold: ${SESSION_ENDED}`]);
    });
});

describe("the page hands the Roles section's read what is its own (main.ts, read as open-apps-wiring.test.ts reads it)", () => {
    const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const from = main.indexOf("const roleRows = rolesAsked<Role>(");
    const handed = main.slice(from, main.indexOf("\n);", from));
    it("the read goes through the moves of host, for as long as the account asked about is the one in use", () => {
        expect(from).toBeGreaterThan(0);
        expect(handed).toContain("readThrough(");
        expect(handed).toContain("() => roles.rolesOf(of),");
        expect(handed).toContain("() => !!who && inUse(who, rolePath) === of,");
    });
    it("why the section could not be read is written to the page's console, in the failure's own words", () => {
        expect(handed).toContain("(of, why) => console.debug(`dock: the shared accounts of ${of} could not be read: ${why.slice(0, 300)}`),");
    });
});
