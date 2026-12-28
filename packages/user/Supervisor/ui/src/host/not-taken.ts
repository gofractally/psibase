/**
 * WHETHER AN ANSWER SAYS THAT THE SIGN-IN IS NOT TAKEN: the one rule for every request this origin makes of a host
 * of the network and reads the answer of itself (the host's own requests, deps.ts; the legacy frame's fetch of a
 * plugin's file, ../utils.ts `wasmFromUrl`).
 *
 * ONLY THE NODE'S SIGN SAYS IT (./passed-over.ts), on whatever answer the request got: a 401 where nobody else pays,
 * a 200 at a door that answers everybody. THE STATUS DOES NOT: a service may answer 401 or 403 in words of its own,
 * which is its word about that one request, and it cannot send the sign. Read by the status, one app's service
 * would decide what becomes of the person's sign-in: a session ended on every page, or a tab taken to the sign-in
 * page, under a token the node took.
 *
 * A REQUEST THAT CARRIED NO TOKEN (`carried` false: it left with no `Authorization`) can get no sign: there the
 * node's 401 says "sign in", and a 403 is the answerer's own word there too.
 *
 * WHAT A CALLER DOES WITH AN ANSWER THAT CARRIES THE SIGN IS ONE THING AT EVERY PLACE, a query's answer and a file's
 * alike, whatever its status: under an account's token it was made for nobody and is not handed on (it is not the
 * answer, it is not the file, and it is not "there is none"). Where nobody is signed in the asker is nobody, and the
 * legacy frame takes a 2xx as theirs (../utils.ts); the host makes no such case, and reads every token's answers
 * alike (deps.ts).
 */
import { PASSED_OVER_HEADER, passedOver } from "./passed-over";

export const notTaken = (res: Pick<Response, "status" | "headers">, carried: boolean): boolean =>
    passedOver(res.headers.get(PASSED_OVER_HEADER)) || (res.status === 401 && !carried);
