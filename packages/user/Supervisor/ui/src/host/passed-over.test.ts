// THE NODE'S SIGN THAT A TOKEN WAS PASSED OVER, AS A PAGE READS IT (host/passed-over.ts; gofractally/psibase#3440).
//
// The node serves a request whose token is no session as one that came without it, and says so on WHATEVER ANSWER
// the request gets: one challenge of the answer's `WWW-Authenticate`, `Bearer error="invalid_token"`, which it joins
// to whatever challenge the answer carries already. THE STATUS TELLS NOTHING: where nobody else pays, the answer is
// a 401, which a request under no token gets too; at a door that answers everybody it is a 200; and a service may
// answer 401 or 403 in words of its own, which no sign comes with. So the reader is handed the header's value and
// nothing else. What a page gives up because of it rests on this reader alone, so each line here is one value a
// browser may hand a page, and what the reader says of it.
import { describe, expect, it } from "vitest";

import { passedOver } from "./passed-over";

/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';

describe("whether an answer's WWW-Authenticate says that the request's token was passed over", () => {
    it("THE VALUE IS THE SIGN: passed over", () => {
        expect(passedOver(SIGN)).toBe(true);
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
        expect(passedOver(challenges)).toBe(true);
    });

    it.each<[string, string | null | undefined]>([
        ["no such header (a request that came under no token, and a service's own refusal, are answered so)", null],
        ["a header the page is handed as nothing", undefined],
        ["an empty header", ""],
        ["a challenge that is no sign", 'Bearer realm="psibase"'],
        ["another error", 'Bearer error="insufficient_scope"'],
        ["the error under another scheme", 'Basic error="invalid_token"'],
        ["a scheme that only ends as the sign's does", 'NotBearer error="invalid_token"'],
        ["the sign's parameter and no scheme", 'error="invalid_token"'],
        ["more after the sign's parameter", 'Bearer error="invalid_token" x'],
        ["the error written without its quotes", "Bearer error=invalid_token"],
        ["the sign's words inside another challenge's quoted string", 'Basic realm="up, Bearer error="invalid_token"'],
        ["the sign's words inside a quoted string that an escaped quote does not close", 'Basic realm="a \\", Bearer error="invalid_token"'],
    ])("NOT IT: %s", (_what, challenges) => {
        expect(passedOver(challenges)).toBe(false);
    });
});
