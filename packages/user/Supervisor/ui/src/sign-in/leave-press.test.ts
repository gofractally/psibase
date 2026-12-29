// @vitest-environment node
// The press of "Log out" on the sign-in page's question (leave-press.ts): what it asks of the page, and in which order.
import { describe, expect, it } from "vitest";

import { type LeaveAt, type LeaveDoors, leavePress } from "./leave-press";

/** An app that is not the dock, at its own origin. */
const WALLET: LeaveAt = { app: "wallet", origin: "https://wallet.net.test" };

/**
 * The page's doors, each writing down what it is asked. The two that answer later also write down when they have
 * answered, a turn after they were asked: a press that does not wait for one writes its next line first. `fails`: what
 * each of those two rejects with, where it does.
 */
const page = (fails: { logout?: unknown; drop?: unknown } = {}) => {
    const asked: string[] = [];
    const warned: unknown[] = [];
    const answers = async (name: string, failure: unknown) => {
        await Promise.resolve();
        asked.push(`${name} answered`);
        if (failure !== undefined) throw failure;
    };
    const doors: LeaveDoors = {
        logout: (app) => {
            asked.push(`logout ${app}`);
            return answers("logout", fails.logout);
        },
        drop: (origin) => {
            asked.push(`drop ${origin}`);
            return answers("drop", fails.drop);
        },
        leave: (app) => void asked.push(`leave ${app}`),
        note: (app) => void asked.push(`note ${app}`),
        warn: (...said) => void warned.push(...said),
    };
    return { doors, asked, warned };
};

/** The press at `at` over `told`'s doors: how it ended ("done", or what it rejected with), what was asked, and what went to the console. */
const pressed = async (at: LeaveAt, told: ReturnType<typeof page>) => {
    const ended = await leavePress(at, told.doors).then(
        () => "done",
        (e: unknown) => e,
    );
    return { ended, asked: told.asked, warned: told.warned };
};

/** The four, as they are asked for the wallet where each waits for the one before it. */
const FOUR = ["logout wallet", "logout answered", "drop https://wallet.net.test", "drop answered", "leave wallet", "note wallet"];

describe('the press of "Log out" for an app that is not the dock', () => {
    it("asks four things, each once the one before it answered: the key store's logout for the app, the host's drop at the app's origin, the record, the note", async () => {
        expect(await pressed(WALLET, page())).toEqual({ ended: "done", asked: FOUR, warned: [] });
    });

    it("a key store that rejects: what it said goes to the console once, and the other three are asked all the same", async () => {
        const refusal = new Error("the plugins did not log the app out");
        expect(await pressed(WALLET, page({ logout: refusal }))).toEqual({ ended: "done", asked: FOUR, warned: [refusal] });
    });

    it("a host that rejects: what it said goes to the console once, and the record and the note are asked all the same", async () => {
        const kept = new Error("the app's host kept its session (500)");
        expect(await pressed(WALLET, page({ drop: kept }))).toEqual({ ended: "done", asked: FOUR, warned: [kept] });
    });

    it("both reject: each is said, in the order they were asked, and the record and the note are asked all the same", async () => {
        const refusal = new Error("the plugins did not log the app out");
        const kept = new Error("the app's host kept its session (500)");
        expect(await pressed(WALLET, page({ logout: refusal, drop: kept }))).toEqual({ ended: "done", asked: FOUR, warned: [refusal, kept] });
    });
});
