// The slot named for the supervisor holds the sign-in to the supervisor
// itself: it is reached by its own fixed path and never by an app's name
// (transit.ts; gofractally/psibase#2390).
import { afterEach, describe, expect, it, vi } from "vitest";

import { isAppName, keysFor, leaveOtk, peekOtk, putFor, putOwnLogin, takeFor, takeOwnLogin, waitingOtk } from "./transit";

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

describe("nothing is asked for where nothing can be (an empty slot is a 404, which a browser lists as a failure)", () => {
    it("NO REQUEST WAITS for the app (a sign-up that began at a person's invite link): the one question is asked, and the clearing asks nothing", async () => {
        answer(404);
        const waited = await waitingOtk("home");
        expect(waited.request).toBeUndefined();
        await waited.clear();
        expect(asked).toEqual(["POST /common/transit/otk/home/peek"]);
    });

    it("a request waits: it is read, and cleared once the account exists", async () => {
        answer(200, "AQAErequest");
        const waited = await waitingOtk("home");
        expect(waited.request).toBe("AQAErequest");
        expect(asked).toEqual(["POST /common/transit/otk/home/peek"]);
        await waited.clear();
        expect(asked).toEqual(["POST /common/transit/otk/home/peek", "POST /common/transit/otk/home/take"]);
    });

    it("the sealed keys are asked for only by a frame that holds the one-time key of a request it made", async () => {
        answer(200, "message.key");
        expect(await keysFor("home", false)).toBeUndefined();
        expect(asked).toEqual([]);
        expect(await keysFor("home", true)).toBe("message.key");
        expect(asked).toEqual(["POST /common/transit/keys/home/take"]);
    });
});

describe("the request of the vault's frame is with the node before the page above goes on (`leaveOtk`)", () => {
    it("is waited for: the answer comes only once the node has kept it", async () => {
        let kept = false;
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init: { method: string }) => {
                asked.push(`${init.method} ${url}`);
                await new Promise((later) => setTimeout(later, 30));
                kept = true;
                return { status: 204, ok: true, text: async () => "" };
            }),
        );
        expect(await leaveOtk("home", "AQAErequest")).toBe(true);
        expect(kept).toBe(true);
        expect(asked).toEqual(["PUT /common/transit/otk/home"]);
    });

    it("but not for ever: a node that does not answer holds the page a moment and no longer", async () => {
        vi.stubGlobal("fetch", vi.fn(() => new Promise(() => undefined)));
        const began = Date.now();
        expect(await leaveOtk("home", "AQAErequest", 40)).toBe(false);
        expect(Date.now() - began).toBeLessThan(1000);
    });
});
