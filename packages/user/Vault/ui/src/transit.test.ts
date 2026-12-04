// The slot named for the supervisor holds the sign-in to the supervisor
// itself: it is reached by its own fixed path and never by an app's name
// (transit.ts; gofractally/psibase#2390).
import { afterEach, describe, expect, it, vi } from "vitest";

import { isAppName, peekOtk, putFor, putOwnLogin, takeFor, takeOwnLogin } from "./transit";

const asked: string[] = [];
const answer = (status: number, body = "") =>
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init: { method: string }) => {
            asked.push(`${init.method} ${url}`);
            return { status, ok: status >= 200 && status < 300, text: async () => body };
        }),
    );

afterEach(() => {
    asked.length = 0;
    vi.unstubAllGlobals();
});

describe("an app's name", () => {
    it("is never the supervisor's or the vault's", () => {
        expect(isAppName("tokens")).toBe(true);
        for (const not of ["supervisor", "vault", "", "Tokens", "a.b", "x/../supervisor", undefined, 7]) expect(isAppName(not)).toBe(false);
    });
});

describe("the supervisor's own sign-in", () => {
    it("is not reached by naming the supervisor as an app: nothing is asked of the node", async () => {
        answer(200, "account.login");
        for (const kind of ["otk", "keys", "login"] as const) {
            expect(await takeFor(kind, "supervisor")).toBeUndefined();
            expect(await putFor(kind, "supervisor", "value")).toBe(false);
            expect(await takeFor(kind, "vault")).toBeUndefined();
        }
        expect(await peekOtk("supervisor")).toBeUndefined();
        expect(asked).toEqual([]);
    });
    it("is left and taken by its own fixed path, and an app's by the app's", async () => {
        answer(200, "account.login");
        expect(await putOwnLogin("account.login")).toBe(true);
        expect(await takeOwnLogin()).toBe("account.login");
        expect(await takeFor("login", "tokens")).toBe("account.login");
        expect(asked).toEqual(["PUT /common/transit/login/supervisor", "POST /common/transit/login/supervisor/take", "POST /common/transit/login/tokens/take"]);
    });
});
