// WHETHER AN ANSWER SAYS THAT THE SIGN-IN IS NOT TAKEN (./not-taken.ts): the node's sign on any status, or a 401 to
// a request that carried no token. Who reads the rule, and what each does with it, is held where it is read
// (deps.test.ts, host-sign-at-a-read.test.ts, ../plugin-file-not-given.test.ts); here the rule itself.
import { describe, expect, it } from "vitest";

import { notTaken } from "./not-taken";

/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';
/** An answer: its status, and the `WWW-Authenticate` the page is handed (null: none). */
const answer = (status: number, challenges: string | null) => ({ status, headers: new Headers(challenges === null ? {} : { "WWW-Authenticate": challenges }) });
const STATUSES = [200, 401, 403, 404, 500];

describe("whether an answer says that the sign-in is not taken (not-taken.ts)", () => {
    it("THE NODE'S SIGN SAYS IT ON ANY STATUS, to a request that carried a token and to one that carried none", () => {
        expect(STATUSES.map((status) => notTaken(answer(status, SIGN), true))).toEqual([true, true, true, true, true]);
        expect(STATUSES.map((status) => notTaken(answer(status, SIGN), false))).toEqual([true, true, true, true, true]);
    });

    it("NO STATUS SAYS IT TO A REQUEST THAT CARRIED A TOKEN: a bare 401 and a bare 403 are the answerer's own word", () => {
        expect(STATUSES.map((status) => notTaken(answer(status, null), true))).toEqual([false, false, false, false, false]);
    });

    it("TO A REQUEST THAT CARRIED NO TOKEN THE 401 SAYS IT, and no other status", () => {
        expect(STATUSES.map((status) => notTaken(answer(status, null), false))).toEqual([false, true, false, false, false]);
    });

    it("A CHALLENGE THAT IS NOT THE SIGN SAYS NOTHING: another scheme's, another scheme's with the sign's parameter, or the sign's words inside another challenge's quoted string", () => {
        expect(notTaken(answer(403, 'Basic realm="up"'), true)).toBe(false);
        expect(notTaken(answer(403, 'Digest error="invalid_token"'), true)).toBe(false);
        expect(notTaken(answer(403, 'Basic realm="Bearer error=\\"invalid_token\\""'), true)).toBe(false);
    });
});
