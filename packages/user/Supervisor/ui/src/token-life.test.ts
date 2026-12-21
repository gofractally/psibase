// How long a session's token has left (token-life.ts `lifeOf`), by this device's clock: what a cookie that holds the
// token is given as its max-age (arrive.ts, sign-in/switch.ts). The clock is set, never waited for.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { lifeOf } from "./token-life";

const NOW = Date.parse("2026-12-02T12:00:00Z");
const SECONDS = NOW / 1000;
const part = (text: string) => Buffer.from(text).toString("base64url");
/** A token whose middle part is `claims`, written as the node writes one (base64url, no padding). */
const jwt = (claims: unknown) => `${part('{"typ":"JWT"}')}.${part(JSON.stringify(claims))}.c2ln`;

beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(NOW);
});
afterEach(() => vi.useRealTimers());

describe("how long a session's token has left (`lifeOf`)", () => {
    it("a token that runs out later: the whole seconds left, however far, and never a second more than is left", () => {
        expect(lifeOf(jwt({ sub: "alice", exp: SECONDS + 3600 }))).toBe(3600);
        expect(lifeOf(jwt({ exp: SECONDS + 1 }))).toBe(1);
        const TEN_YEARS = 10 * 365 * 24 * 3600;
        expect(lifeOf(jwt({ exp: SECONDS + TEN_YEARS }))).toBe(TEN_YEARS);
        // (The clock between two seconds: the part of a second that is left is not counted.)
        vi.setSystemTime(NOW + 400);
        expect(lifeOf(jwt({ exp: SECONDS + 3600 }))).toBe(3599);
    });
    it("a token that has run out, or runs out now: 0, never less", () => {
        expect(lifeOf(jwt({ exp: SECONDS - 1 }))).toBe(0);
        expect(lifeOf(jwt({ exp: SECONDS }))).toBe(0);
        expect(lifeOf(jwt({ exp: 0 }))).toBe(0);
        expect(lifeOf(jwt({ exp: -5 }))).toBe(0);
    });
    it("a token with no readable exp: nothing, not a guess", () => {
        expect(lifeOf(jwt({ sub: "alice" }))).toBeUndefined();
        expect(lifeOf(jwt({ exp: String(SECONDS + 3600) }))).toBeUndefined();
        expect(lifeOf(jwt({ exp: null }))).toBeUndefined();
        expect(lifeOf(jwt({ exp: [SECONDS + 3600] }))).toBeUndefined();
        // (A middle part that is not an object, is not JSON, is not there.)
        expect(lifeOf(jwt(null))).toBeUndefined();
        expect(lifeOf(`${part('{"typ":"JWT"}')}.${part("not json")}.c2ln`)).toBeUndefined();
        expect(lifeOf("no-dots-at-all")).toBeUndefined();
        expect(lifeOf("")).toBeUndefined();
    });
    it("the middle part is read in the URL alphabet (- and _), as the node writes it", () => {
        const token = jwt({ exp: SECONDS + 3600, note: "???>>>" });
        const middle = token.split(".")[1];
        expect(middle).toMatch(/-/);
        expect(middle).toMatch(/_/);
        expect(lifeOf(token)).toBe(3600);
    });
});
