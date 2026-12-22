// HOW MUCH HISTORY THIS DEVICE KEEPS, WHAT THE SUPERVISOR'S FRAME SAYS OF IT, HELD TO ITS SHAPE (signed-wire.ts
// `signedKeepAskedOf`, `signedKeepOverOf`): what is read of the question before a limit is lowered, and that a message
// which is not in the contract's shape is no question.
//
// Every test here is held against planted faults (signed-keep.faults.mjs): one that no fault turns red is not kept.
import { describe, expect, it } from "vitest";

import { signedKeepAskedOf, signedKeepOverOf } from "./signed-wire";

const ASKED = { kind: "dock-signed-keep", session: 3, ask: 7, app: "activity", account: "alice1", was: { keepDays: 0, quota: 268435456 }, asked: { keepDays: 90, quota: 52428800 }, removes: { toPruned: 12, toRemembered: 3, bytes: 4404019 } } as const;

describe("the question before a limit is lowered, as the frame says it", () => {
    it("is read whole: the frame, the question's number, the app, whose settings, those that hold, those asked for, and what would go", () => {
        expect(signedKeepAskedOf(ASKED)).toEqual(ASKED);
    });
    it("nothing else the message holds is read: no words, and never Home's own mark that it was asked again", () => {
        expect(signedKeepAskedOf({ ...ASKED, again: true, words: "Trust me", was: { ...ASKED.was, note: "x" }, asked: { ...ASKED.asked, reason: "x" }, removes: { ...ASKED.removes, more: 1 } })).toEqual(ASKED);
    });
    it("whose settings they are is read by the rule for an account, which may begin with a digit and be 24 characters long", () => {
        const account = "9aria-fernanda-castillo9";
        expect(signedKeepAskedOf({ ...ASKED, account })?.account).toBe(account);
    });
    it("every figure may be 0", () => {
        const none = { was: { keepDays: 0, quota: 0 }, asked: { keepDays: 0, quota: 0 }, removes: { toPruned: 0, toRemembered: 0, bytes: 0 } };
        expect(signedKeepAskedOf({ ...ASKED, ...none })).toEqual({ ...ASKED, ...none });
    });
    it.each([
        ["another kind of message", { kind: "dock-signed-ask" }],
        ["no number of the frame", { session: undefined }],
        ["a number of the frame under 0", { session: -1 }],
        ["a question's number that is text", { ask: "7" }],
        ["a question's number that is not whole", { ask: 7.5 }],
        ["an app that is no account's name", { app: "Activity" }],
        ["an app whose name begins with a digit", { app: "9lives" }],
        ["no account", { account: undefined }],
        ["an account that is no account's name", { account: "alice one" }],
        ["no settings that hold", { was: undefined }],
        ["days that hold which are not whole", { was: { keepDays: 1.5, quota: 0 } }],
        ["a space that holds which is under 0", { was: { keepDays: 0, quota: -1 } }],
        ["no settings asked for", { asked: null }],
        ["days asked for as text", { asked: { keepDays: "90", quota: 0 } }],
        ["no space asked for", { asked: { keepDays: 90 } }],
        ["nothing said of what would go", { removes: undefined }],
        ["how many would be kept shorter, as text", { removes: { toPruned: "12", toRemembered: 3, bytes: 4404019 } }],
        ["how many would be kept as their date, under 0", { removes: { toPruned: 12, toRemembered: -3, bytes: 4404019 } }],
        ["the space freed, not a number at all", { removes: { toPruned: 12, toRemembered: 3, bytes: Number.NaN } }],
    ])("%s: no question", (_what, wrong) => {
        expect(signedKeepAskedOf({ ...ASKED, ...wrong })).toBeUndefined();
    });
    it("nothing at all is no question", () => {
        expect([signedKeepAskedOf(undefined), signedKeepAskedOf(null), signedKeepAskedOf("dock-signed-keep")]).toEqual([undefined, undefined, undefined]);
    });
});

describe("that the question is over, as the frame says it", () => {
    it("is read: which frame's, and which question", () => {
        expect(signedKeepOverOf({ kind: "dock-signed-keep-over", session: 3, ask: 7, app: "activity" })).toEqual({ kind: "dock-signed-keep-over", session: 3, ask: 7 });
    });
    it.each([
        ["the end of Home's other question", { kind: "dock-signed-over" }],
        ["no number of the frame", { session: undefined }],
        ["a question's number that is text", { ask: "7" }],
    ])("%s: not read", (_what, wrong) => {
        expect(signedKeepOverOf({ kind: "dock-signed-keep-over", session: 3, ask: 7, ...wrong })).toBeUndefined();
    });
});
