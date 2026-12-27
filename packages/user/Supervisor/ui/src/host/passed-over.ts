/**
 * THE NODE'S SIGN THAT A TOKEN WAS PASSED OVER, AS A PAGE READS IT (gofractally/psibase#3440).
 *
 * A sign-in token that is no session any more (it ran out, it was retired, or the node no longer takes it) is PASSED
 * OVER by the node: the request is served as one that came without it. The node says so ON WHATEVER ANSWER THAT
 * REQUEST GETS, with one challenge of the answer's `WWW-Authenticate` (packages/local/XHttp/src/XHttp.cpp,
 * `signPassedOver`):
 *
 *     Bearer error="invalid_token"
 *
 * THE STATUS TELLS NOTHING, AND IS NOT READ HERE. Where nobody else pays for such a request it is refused with a
 * 401, which a request that came with no token at all gets too. At a door that answers everybody it is answered
 * 200, as nobody's request. And a service may answer 401 or 403 in words of its own: that is its word about the
 * request, and says nothing of a token. THE SIGN ALONE TELLS: a chain service cannot send this header at all (the
 * chain's HTTP service refuses a reply that carries it), and the node takes every challenge of this form off a
 * node-local service's reply and off what a proxied origin sent, before it decides its own. It leaves the sign off
 * an answer a cache may keep; and it names the header in the answer's `Access-Control-Expose-Headers`, so a page of
 * another origin is handed it.
 *
 * THE VALUE IS A LIST, AND THE SIGN IS ONE MEMBER OF IT. The node joins the sign to a challenge the answer carries
 * already (`Basic realm="up", Bearer error="invalid_token"`), so the value is read member by member, the members
 * parted by the commas that stand OUTSIDE quoted strings, as the node itself reads such a list:
 *   - the whole value compared with the sign would miss it beside another challenge;
 *   - the sign's words looked for anywhere in the value, or a list cut at every comma, would take them out of the
 *     middle of another challenge's quoted string, where they are that challenge's text and no member.
 * A member is the sign where it is the scheme `Bearer` (in any case, as a scheme is read), spaces, and the one
 * parameter as the node writes it.
 *
 * This file imports nothing: it is read by the code that sends a plugin's request (plugin/plugin-host.ts) and by
 * the host's own requests, where there may be no page (deps.ts).
 */

/** The answer's header that carries the sign. */
export const PASSED_OVER_HEADER = "WWW-Authenticate";

/** The sign's scheme (compared in lower case) and its one parameter, to the letter. */
const SCHEME = "bearer";
const PARAMETER = 'error="invalid_token"';

const blank = (ch: string | undefined): boolean => ch === " " || ch === "\t";

/**
 * The members of a header's list: parted by the commas that stand outside quoted strings. Inside a quoted string an
 * escaped character is stepped over; one that is not closed runs to the end of the list.
 */
const members = (list: string): string[] => {
    const found: string[] = [];
    let start = 0;
    let i = 0;
    while (i < list.length) {
        if (list[i] === '"') {
            for (++i; i < list.length && list[i] !== '"'; ++i) if (list[i] === "\\") ++i;
            ++i;
        } else if (list[i] === ",") {
            found.push(list.slice(start, i));
            start = ++i;
        } else ++i;
    }
    found.push(list.slice(start));
    return found;
};

/** Whether one member of the list is the sign. */
const isSign = (member: string): boolean => {
    let from = 0;
    let to = member.length;
    while (from < to && blank(member[from])) ++from;
    while (to > from && blank(member[to - 1])) --to;
    let cut = from;
    while (cut < to && !blank(member[cut])) ++cut;
    if (cut === from || cut === to || member.slice(from, cut).toLowerCase() !== SCHEME) return false;
    while (cut < to && blank(member[cut])) ++cut;
    return member.slice(cut, to) === PARAMETER;
};

/**
 * Whether an answer says that the token its request came under was passed over: `challenges`, the value of the
 * answer's `WWW-Authenticate` as the browser hands it to the page (null or undefined: the page is handed none), holds
 * the sign as one member of its list. Whatever the answer's status: the caller hands none.
 */
export const passedOver = (challenges: string | null | undefined): boolean => typeof challenges === "string" && members(challenges).some(isSign);
