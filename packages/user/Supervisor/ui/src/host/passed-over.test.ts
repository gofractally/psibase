// THE NODE'S SIGN THAT A TOKEN WAS PASSED OVER, AS A PAGE READS IT (host/passed-over.ts; gofractally/psibase#3440).
//
// A request the node refuses for want of a session is a 401 whether it came under a token that is over or under
// none: the status does not tell the two apart. The node's sign does: one challenge of the answer's
// `WWW-Authenticate`, `Bearer error="invalid_token"`, which it joins to whatever challenge the answer carries
// already. What a page gives up because of it rests on this reader alone, so each line here is one answer a
// browser may hand a page, and what the reader says of it.
import { describe, expect, it } from "vitest";

import { passedOver } from "./passed-over";

/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';

describe("whether an answer says that the request's token was passed over and refused", () => {
    it("A 401 WHOSE WWW-Authenticate IS THE SIGN: passed over", () => {
        expect(passedOver(401, SIGN)).toBe(true);
    });

    it.each([
        ["beside a challenge the answer carried already (the node joins it as the last member)", `Basic realm="up", ${SIGN}`],
        ["beside another challenge of its own scheme", `Bearer realm="psibase", ${SIGN}`],
        ["before another challenge", `${SIGN}, Basic realm="up"`],
        ["the scheme in another case", 'bearer error="invalid_token"'],
        ["the scheme in capitals, more than one space after it", 'BEARER   error="invalid_token"'],
        ["spaces and tabs around the members, a comma inside another member's quoted string", ` Basic realm="a, b" ,\t${SIGN}\t `],
        ["after a quoted string with an escaped quote in it", `Basic realm="a \\" b", ${SIGN}`],
    ])("THE SIGN AS ONE MEMBER OF THE LIST, %s: passed over", (_how, challenges) => {
        expect(passedOver(401, challenges)).toBe(true);
    });

    it.each<[string, number | undefined, string | null | undefined]>([
        ["a 401 with no such header (a request that came under no token is refused so)", 401, null],
        ["a 401 whose header the page is handed as nothing", 401, undefined],
        ["a 401 with an empty header", 401, ""],
        ["a 401 with a challenge that is no sign", 401, 'Bearer realm="psibase"'],
        ["a 401 with another error", 401, 'Bearer error="insufficient_scope"'],
        ["a 401 with the error under another scheme", 401, 'Basic error="invalid_token"'],
        ["a 401 with a scheme that only ends as the sign's does", 401, 'NotBearer error="invalid_token"'],
        ["a 401 with the sign's parameter and no scheme", 401, 'error="invalid_token"'],
        ["a 401 with more after the sign's parameter", 401, 'Bearer error="invalid_token" x'],
        ["a 401 with the error written without its quotes", 401, "Bearer error=invalid_token"],
        ["a 401 with the sign's words inside another challenge's quoted string", 401, 'Basic realm="up, Bearer error="invalid_token"'],
        ["a 401 with the sign's words inside a quoted string that an escaped quote does not close", 401, 'Basic realm="a \\", Bearer error="invalid_token"'],
        ["the sign on a 200 (somebody else paid for the request: it was answered)", 200, SIGN],
        ["the sign on a 403", 403, SIGN],
        ["the sign on a 500", 500, SIGN],
        ["the sign with no status (the request was not answered)", undefined, SIGN],
    ])("NOT IT: %s", (_what, status, challenges) => {
        expect(passedOver(status, challenges)).toBe(false);
    });
});
