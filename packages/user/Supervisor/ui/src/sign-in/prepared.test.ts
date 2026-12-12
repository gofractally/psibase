// A transaction the node signed for the page to send (sign-in/prepared.ts;
// gofractally/psibase#2512): asked for again once when the chain refuses it
// for its time, and a plain sentence when that fails too.
import { describe, expect, it, vi } from "vitest";

import { OutOfTime, outOfWindow, sendPrepared } from "./prepared";

const LATE = "It took too long. Sign in again.";
const expired = () => Promise.reject(new Error("transaction has expired"));
const early = () => Promise.reject(new Error("transaction was submitted too early"));

describe("the chain's refusal of a transaction for its time", () => {
    it("is known by either of its two sentences, wherever they stand in the error", () => {
        expect(outOfWindow(new Error("transaction has expired"))).toBe(true);
        expect(outOfWindow(new Error("transact: Transaction has expired"))).toBe(true);
        expect(outOfWindow(new Error("transaction was submitted too early"))).toBe(true);
        expect(outOfWindow("transaction has expired")).toBe(true);
    });

    it("is not any other failure", () => {
        expect(outOfWindow(new Error("sequence 5 is not above the last, 7"))).toBe(false);
        expect(outOfWindow(new Error("Could not reach the network. Try again."))).toBe(false);
        expect(outOfWindow(undefined)).toBe(false);
    });
});

describe("a transaction the node signed, sent by the page", () => {
    it("is asked for once and sent once when the chain takes it", async () => {
        const ask = vi.fn(async () => "aa");
        const push = vi.fn(async () => undefined);
        expect(await sendPrepared(ask, push, LATE)).toBe(1);
        expect(ask).toHaveBeenCalledTimes(1);
        expect(push).toHaveBeenCalledWith("aa");
    });

    it("is asked for again, once, when it has expired, and the one signed anew is what is sent", async () => {
        const ask = vi.fn().mockResolvedValueOnce("aa").mockResolvedValueOnce("bb");
        const push = vi.fn().mockImplementationOnce(expired).mockResolvedValueOnce(undefined);
        expect(await sendPrepared(ask, push, LATE)).toBe(2);
        expect(push.mock.calls).toEqual([["aa"], ["bb"]]);
    });

    it("is asked for again when it was submitted too early", async () => {
        const ask = vi.fn().mockResolvedValueOnce("aa").mockResolvedValueOnce("bb");
        const push = vi.fn().mockImplementationOnce(early).mockResolvedValueOnce(undefined);
        expect(await sendPrepared(ask, push, LATE)).toBe(2);
    });

    it("tells the visitor the caller's sentence, never the chain's words, when the second has expired too; it is not asked for a third time", async () => {
        const ask = vi.fn(async () => "aa");
        const push = vi.fn(expired);
        const failed = await sendPrepared(ask, push, LATE).catch((e) => e);
        expect(failed).toBeInstanceOf(OutOfTime);
        expect(failed.message).toBe(LATE);
        expect(ask).toHaveBeenCalledTimes(2);
        expect(push).toHaveBeenCalledTimes(2);
    });

    it("tells the same sentence when the service will not sign a second (a recovery grant is used up by the first)", async () => {
        const ask = vi.fn().mockResolvedValueOnce("aa").mockRejectedValueOnce(new Error("Sign in with the provider the account was created with first."));
        const push = vi.fn(expired);
        const failed = await sendPrepared(ask, push, LATE).catch((e) => e);
        expect(failed).toBeInstanceOf(OutOfTime);
        expect(failed.message).toBe(LATE);
        expect(push).toHaveBeenCalledTimes(1);
    });

    it("does not ask again for any other failure: that one is thrown as it is", async () => {
        const ask = vi.fn(async () => "aa");
        const push = vi.fn(() => Promise.reject(new Error("The transaction was not applied.")));
        await expect(sendPrepared(ask, push, LATE)).rejects.toThrow("The transaction was not applied.");
        expect(ask).toHaveBeenCalledTimes(1);
    });

    it("does not send anything when the first ask fails", async () => {
        const ask = vi.fn(() => Promise.reject(new Error("Could not reach the network. Try again.")));
        const push = vi.fn(async () => undefined);
        await expect(sendPrepared(ask, push, LATE)).rejects.toThrow("Could not reach the network");
        expect(push).not.toHaveBeenCalled();
    });

    it("throws a failure of the second send that is not about time as it is", async () => {
        const ask = vi.fn(async () => "aa");
        const push = vi.fn().mockImplementationOnce(expired).mockImplementationOnce(() => Promise.reject(new Error("That account is not frozen.")));
        const failed = await sendPrepared(ask, push, LATE).catch((e) => e);
        expect(failed).not.toBeInstanceOf(OutOfTime);
        expect(failed.message).toBe("That account is not frozen.");
    });
});
