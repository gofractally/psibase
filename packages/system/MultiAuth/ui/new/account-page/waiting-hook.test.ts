// WHAT WAITS IN ONE SHARED ACCOUNT, WATCHED (`onWaitingChanged`): the shared account's hooks module
// (../src/account-hooks.js) as it is, over the client plugin as a live query meets it. The request bytes the module's
// prepared query makes are the very bytes the plugin's own tests make for the same text, and the answers read here
// are bytes the plugin wrote in those tests as other people acted (../src/fixtures/waiting.*, kept by
// ../../../client-plugin/tests/page_queries.rs):
//
//   waiting.answer             alice approves in larimerllc, where proposal 31 of bob's is open, and views famtrust
//   waiting.rejected.answer    carol rejected 31: it stays open, and only who rejected it differs
//   waiting.approved.answer    carol approved it after all
//   waiting.other.answer       bob proposed something in famtrust: what waits in larimerllc is as it was
//   waiting.unfollowed.answer  the same, and the plugin no longer follows the node's events
//
// Held here: what the hook TELLS and when, and that a watch that is closed leaves nothing behind at the plugin.
// (What the page does when told: waiting-live.test.ts.)
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { world } from "./world";

type Told = { followed: boolean };
const { hooks } = (await import("../src/account-hooks.js" as string)) as { hooks: { onWaitingChanged: (account: string, fn: (state: Told) => void) => () => void } };

type Item = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
/** A live query the module opened at the plugin: its request, where its answers go, and whether it was ended. */
type Opened = { query: Uint8Array; onItem: (item: Item) => void; onEnd?: (error?: string) => void; ended: boolean };
let opened: Opened[] = [];
let state: State;
const stateHandlers = new Set<(state: State) => void>();
const sessionHandlers = new Set<(state: State) => void>();

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../src/fixtures", `${name}.bin`)));
/** The plugin answers the newest query with the bytes it wrote as `name`. */
const answer = (name: string, followed = true) => opened[opened.length - 1].onItem({ block: 43, pending: false, followed, answer: fixture(name) });
/** The plugin's state as the library says it: to those who follow the state, or (the plugin started again) the session. */
const setState = (next: State, session = false) => {
    state = next;
    for (const handler of [...(session ? sessionHandlers : stateHandlers)]) handler(next);
};
/** A watch of `account`, with everything it was told. */
const watch = (account: string) => {
    const told: Told[] = [];
    return { told, stop: hooks.onWaitingChanged(account, (now) => void told.push(now)) };
};

beforeEach(() => {
    opened = [];
    stateHandlers.clear();
    sessionHandlers.clear();
    state = { status: "live", user: "alice", reason: "" };
    world.plugin = {
        live: (query, onItem, onEnd) => {
            const one = { query, onItem, onEnd, ended: false };
            opened.push(one);
            return () => void (one.ended = true);
        },
        onState: (handler) => {
            stateHandlers.add(handler);
            handler(state);
            return () => void stateHandlers.delete(handler);
        },
        onSession: (handler) => {
            sessionHandlers.add(handler);
            return () => void sessionHandlers.delete(handler);
        },
    };
});

describe("what waits in a shared account, watched", () => {
    it("is asked in the plugin's own bytes: ONE live query, whose request is what the plugin's tests prepare from the same text", () => {
        watch("larimerllc");
        expect(opened.map((one) => [...one.query])).toEqual([[...fixture("waiting.request")]]);
    });

    it("tells at the first answer, and that changes arrive by themselves", () => {
        const { told } = watch("larimerllc");
        expect(told).toEqual([]);
        answer("waiting.answer");
        expect(told).toEqual([{ followed: true }]);
    });

    it("tells when what waits in the account changed by somebody else's doing (a rejection alone, an approval), and not for an answer that says the same again", () => {
        const { told } = watch("larimerllc");
        answer("waiting.answer");
        answer("waiting.rejected.answer");
        expect(told.length).toBe(2);
        answer("waiting.rejected.answer");
        expect(told.length).toBe(2);
        answer("waiting.approved.answer");
        expect(told).toEqual([{ followed: true }, { followed: true }, { followed: true }]);
    });

    it("does not tell a change in ANOTHER account of the person's; a watch of that account is told it", () => {
        const here = watch("larimerllc");
        answer("waiting.approved.answer");
        answer("waiting.other.answer");
        expect(here.told.length).toBe(1);
        const there = watch("famtrust");
        answer("waiting.approved.answer");
        answer("waiting.other.answer");
        expect(there.told).toEqual([{ followed: true }, { followed: true }]);
    });

    it("says of an account that is not among the person's own that its changes do NOT arrive by themselves, whatever the plugin follows, and says it once", () => {
        const { told } = watch("bookclub");
        answer("waiting.answer");
        expect(told).toEqual([{ followed: false }]);
        answer("waiting.other.answer");
        expect(told.length).toBe(1);
    });

    it("says so when the plugin no longer follows the node's events, once, though nothing that waits changed", () => {
        const { told } = watch("larimerllc");
        answer("waiting.other.answer");
        answer("waiting.unfollowed.answer", false);
        expect(told).toEqual([{ followed: true }, { followed: false }]);
        answer("waiting.unfollowed.answer", false);
        expect(told.length).toBe(2);
    });

    it("tells an answer that cannot be read, and a query the plugin ended, as not followed", () => {
        const { told } = watch("larimerllc");
        answer("waiting.answer");
        opened[0].onItem({ block: 44, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        expect(told).toEqual([{ followed: true }, { followed: false }]);
        const ended = watch("larimerllc");
        opened[1].onEnd!("lost: as the host says it");
        expect(ended.told).toEqual([{ followed: false }]);
    });

    it("asked anew (the plugin started again), tells at the first answer again, though it says what the last one said", () => {
        const { told } = watch("larimerllc");
        answer("waiting.answer");
        setState({ status: "live", user: "alice", reason: "" }, true);
        expect(opened.map((one) => one.ended)).toEqual([true, false]);
        answer("waiting.answer");
        expect(told).toEqual([{ followed: true }, { followed: true }]);
    });

    it("CLOSED, LEAVES NOTHING BEHIND: the plugin's live query is ended, and neither the plugin's state nor its session is listened to any more", () => {
        const { told, stop } = watch("larimerllc");
        answer("waiting.answer");
        expect([opened[0].ended, stateHandlers.size, sessionHandlers.size]).toEqual([false, 1, 1]);
        stop();
        expect([opened[0].ended, stateHandlers.size, sessionHandlers.size]).toEqual([true, 0, 0]);
        // Whoever signs in next, and a plugin started again, open nothing for a watch that was closed.
        setState({ status: "live", user: "bob", reason: "" });
        setState({ status: "live", user: "bob", reason: "" }, true);
        expect(opened.length).toBe(1);
        expect(told.length).toBe(1);
    });

    it("has no query open while nobody is signed in at the plugin, and ends the one it had when they sign out", () => {
        state = { status: "starting", user: "", reason: "" };
        watch("larimerllc");
        expect(opened.length).toBe(0);
        setState({ status: "live", user: "alice", reason: "" });
        expect(opened.map((one) => one.ended)).toEqual([false]);
        setState({ status: "live", user: "", reason: "" });
        expect(opened.map((one) => one.ended)).toEqual([true]);
    });
});
