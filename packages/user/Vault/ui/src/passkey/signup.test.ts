// How the vault's page has an account made and the sign-in it signs
// (signup.ts; gofractally/psibase#2390, #2532).
import { describe, expect, it, vi } from "vitest";

import { loginData } from "../login-tx";
import { type Outcome, createAccount } from "./signup";

describe("having the account made", () => {
    const made: Outcome = { created: true };
    const no = (code: "not-confirmed" | "unreachable" | "name-taken"): Outcome => ({ created: false, code });

    it("is one request when the account is created", async () => {
        const create = vi.fn(async () => made);
        const standing = vi.fn(async () => made);
        expect(await createAccount(create, standing, { pause: 0 })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(1);
        expect(standing).not.toHaveBeenCalled();
    });

    it("asks again, once, when the network did not confirm it in time: the second request is what signs anew", async () => {
        const create = vi.fn().mockResolvedValueOnce(no("not-confirmed")).mockResolvedValueOnce(made);
        const onAgain = vi.fn();
        expect(await createAccount(create, async () => made, { pause: 0, onAgain })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(2);
        expect(onAgain).toHaveBeenCalledTimes(1);
    });

    it("asks no third time: twice not confirmed is what the visitor is told", async () => {
        const create = vi.fn(async () => no("not-confirmed"));
        expect(await createAccount(create, async () => made, { pause: 0 })).toEqual(no("not-confirmed"));
        expect(create).toHaveBeenCalledTimes(2);
    });

    it("does not ask again for a refusal that another request would not change", async () => {
        const create = vi.fn(async () => no("name-taken"));
        expect(await createAccount(create, async () => made, { pause: 0 })).toEqual(no("name-taken"));
        expect(create).toHaveBeenCalledTimes(1);
    });

    it("is one request for a try the visitor pressed for themselves", async () => {
        const create = vi.fn(async () => no("not-confirmed"));
        expect(await createAccount(create, async () => made, { pause: 0, again: false })).toEqual(no("not-confirmed"));
        expect(create).toHaveBeenCalledTimes(1);
    });

    it("asks where the sign-up stands when the connection was lost, and does not tell the keys again for that", async () => {
        const create = vi.fn(async () => no("unreachable"));
        const standing = vi.fn().mockResolvedValueOnce(no("unreachable")).mockResolvedValueOnce(made);
        expect(await createAccount(create, standing, { pause: 0 })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(1);
        expect(standing).toHaveBeenCalledTimes(2);
    });

    it("asks again when where it stands is not confirmed (the first request was lost, or its transaction ran out)", async () => {
        const create = vi.fn().mockResolvedValueOnce(no("unreachable")).mockResolvedValueOnce(made);
        const standing = vi.fn(async () => no("not-confirmed"));
        expect(await createAccount(create, standing, { pause: 0 })).toEqual(made);
        expect(create).toHaveBeenCalledTimes(2);
        expect(standing).toHaveBeenCalledTimes(1);
    });

    it("gives up asking where it stands after three times", async () => {
        const standing = vi.fn(async () => no("unreachable"));
        expect(await createAccount(async () => no("unreachable"), standing, { pause: 0 })).toEqual(no("unreachable"));
        expect(standing).toHaveBeenCalledTimes(3);
    });
});

describe("the sign-in's argument", () => {
    it("is the root host as a record of one string", () => {
        expect(Array.from(loginData("ab"))).toEqual([4, 0, 0, 0, 4, 0, 0, 0, 0x61, 0x62]);
    });
});
