// ON THE WAY TO THE VAULT'S OWN PAGE, THE NODE IS TOLD OF THE VISITOR FIRST. The vault's own page reads the chain
// when it stands, and the node answers that read for a browser it knows: one that carries the network-wide cookie
// of a visitor. A browser that signed in a moment ago, or whose cookie has run out, carries none until the session
// is posted into the app, and that is after the vault's page. So before the tab goes there this page posts the
// visitor to its own host, once, and goes on only when the node has taken it.
//
// THE RULE HERE OWNS THE ORDER: the post, and only then what is kept for the way back, what the vault is told, and
// the tab's leaving. The page hands in its doings and decides nothing (main.ts `submitSession`).
//
// THE POST: to this page's own host, by an address with no host in it, `/common/accept-session`, the route that
// takes a session's form from this origin alone. `visitorOnly`: the visitor's cookie and no session of this host.
// `ifNoVisitor`: only where the browser carries none that stands, so that one set for the whole of a session is
// never made shorter by this. `maxAge`: ten minutes, the time a visit to the vault's page is good for, or what the
// token has left where that is less. NEVER NOTHING: the route refuses a form that asks for no time, so a token
// with no whole second left is not posted at all.
//
// THE TOKEN IS SAID TWICE: in the form, which the route reads, and as the request's bearer. The node's sign that a
// token is no session (../host/passed-over.ts) speaks of a REQUEST'S OWN session, its bearer or its host's session
// cookie, and of nothing a form carries. Said as the bearer, the form's token is the one the sign speaks of.
//
// THE ROUTE'S ANSWERS, AND WHAT THE PAGE DOES WITH EACH:
//   - 200: THE BROWSER CARRIES A VISITOR'S COOKIE THAT STANDS, set now or standing before. The step goes on,
//     whatever else the answer carries.
//   - 401 WITH THE NODE'S SIGN: no visitor stands and the form's token would not stand as one. For a token a
//     sign-in of this network gave the page, the route's 401 comes with the sign, the token being the request's
//     bearer. THE GUEST SESSION THIS PAGE HOLDS HAS ENDED, and so it has where the token has no whole second left:
//     the page goes its own way for that (`ended`), and this posts no more.
//   - 400, 403: THE NETWORK REFUSES THE REQUEST, and would refuse it the same again. The page says so with the
//     accounts as the way on and no "Try again" (`refused`), and this posts no more.
//   - ANY OTHER ANSWER, a 401 without the sign among them, AND NONE: the page says so on its one-sentence screen,
//     with "Try again", which is this step once more (`says`).
// In none of the last three is anything kept, the vault told anything or the tab sent. The step says each itself
// and hands its caller no failure: a caller reads a failure of this road as the account's, which this is not.
//
// WHY THE STATUS IS READ BESIDE THE SIGN. Elsewhere the sign alone tells and the status nothing. Here the sign rides
// other answers of this route too: a token that is no session, posted by a browser whose visitor's cookie stands,
// is answered 200 with it, and the host's own session cookie can bring it onto any answer. So the ended way is
// taken on the route's 401 with the sign and on nothing else.
import { PASSED_OVER_HEADER, passedOver } from "../host/passed-over";

/** The route that takes a session's form from this page's origin. No host: the page's own. */
const ROUTE = "/common/accept-session";

/** The longest the node is asked to know the browser by this post, in seconds: what a visit to the vault's page is good for. */
const VISIT_S = 600;

/** What the page says where the post is answered by none of the route's own answers, or not at all. */
const NOT_REACHED = "Could not reach the network.";

/** What the page says where the route refuses the form (as the sign-in pages say a request the network refuses: ./failed.ts). */
const REFUSED = "The network refused the request.";

/**
 * How the form is posted. The referrer policy is stated on the request so that the page's origin is said with it
 * whatever policy the document goes by (the route takes the form from this origin alone); this browser's cookies go
 * with it and the one the answer sets is kept; and the form's token is the request's bearer too, so that the node's
 * sign on the answer speaks of that token.
 */
export interface PostInit {
    method: "POST";
    credentials: "same-origin";
    referrerPolicy: "strict-origin-when-cross-origin";
    headers: { "Content-Type": "application/x-www-form-urlencoded"; Authorization: `Bearer ${string}` };
    body: string;
}

/** What a post was answered with: its status, and its headers as the browser hands them to the page. */
export interface Answer {
    status: number;
    headers: { get: (name: string) => string | null };
}

/** The page's doings. `Kept`: what `keep` hands on to the two after it; `Told`: what the vault answered. */
export interface Doings<Kept, Told> {
    /** The session the visitor signed in with: its token, and when that ends (seconds since the epoch). */
    session: { token: string; exp: number };
    /** The time now, in milliseconds. */
    now: () => number;
    /** One request, made: what it was answered with. Rejects where it was not answered. */
    post: (address: string, init: PostInit) => Promise<Answer>;
    /** What is kept for the way back from the vault's page. */
    keep: () => Kept | Promise<Kept>;
    /** What the vault is told of the visit. */
    tell: (kept: Kept) => Told | Promise<Told>;
    /** The tab goes to the vault's page. */
    leave: (kept: Kept, told: Told) => void;
    /** The page shows that it is at work again. */
    waiting: () => void;
    /** The page's one-sentence screen: `said`, and `again` on its "Try again". */
    says: (said: string, again: () => void) => void;
    /** The page's way for a guest session that has ended. */
    ended: () => void;
    /** The page's one-sentence screen with the accounts as its one way on: `said`, and nothing to ask again with. */
    refused: (said: string) => void;
}

/** The form, asking for `seconds` (one at least: digits alone, and never nothing). */
const form = (token: string, seconds: number): string =>
    new URLSearchParams({
        token,
        maxAge: String(seconds),
        path: "/",
        visitorOnly: "1",
        ifNoVisitor: "1",
    }).toString();

/**
 * The step, once: what came of it. No post where the token has no whole second left; else the one post and how the
 * route answered it (the list above).
 */
const asked = async <Kept, Told>(doing: Doings<Kept, Told>): Promise<"taken" | "ended" | "refused" | "not-reached"> => {
    const left = doing.session.exp - Math.floor(doing.now() / 1000);
    if (left < 1) return "ended";
    let answer: Answer;
    try {
        answer = await doing.post(ROUTE, {
            method: "POST",
            credentials: "same-origin",
            referrerPolicy: "strict-origin-when-cross-origin",
            headers: { "Content-Type": "application/x-www-form-urlencoded", Authorization: `Bearer ${doing.session.token}` },
            body: form(doing.session.token, Math.min(VISIT_S, left)),
        });
    } catch {
        return "not-reached";
    }
    if (answer.status === 200) return "taken";
    if (answer.status === 401 && passedOver(answer.headers.get(PASSED_OVER_HEADER))) return "ended";
    if (answer.status === 400 || answer.status === 403) return "refused";
    return "not-reached";
};

/**
 * The step. It ends when the tab has been sent, or with what `keep` or `tell` threw: that is the caller's, as where
 * there is no post. While the post is not taken it does not end: on the "Try again" screen the press is waited for,
 * and one press is one more step however often it is pressed; where the session has ended or the request is refused
 * the page has said the last of it, and nothing more is posted.
 */
export const visitorFirst = async <Kept, Told>(doing: Doings<Kept, Told>): Promise<void> => {
    for (;;) {
        const came = await asked(doing);
        if (came === "taken") break;
        if (came === "not-reached") {
            await new Promise<void>((pressed) =>
                doing.says(NOT_REACHED, () => {
                    doing.waiting();
                    pressed();
                }),
            );
            continue;
        }
        if (came === "ended") doing.ended();
        else doing.refused(REFUSED);
        // (The page stands on what it said: its caller is handed neither an end nor a failure.)
        return new Promise<never>(() => undefined);
    }
    const kept = await doing.keep();
    const told = await doing.tell(kept);
    doing.leave(kept, told);
};
