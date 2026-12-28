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
// token has left where that is less. The route answers the same whether it set the cookie or left one standing, so
// only "200 or not" is read.
//
// NOT ANSWERED 200, OR NOT ANSWERED: the page says so on its one-sentence screen, with "Try again", which is this
// step once more. Nothing is kept, the vault is told nothing and the tab stays. The step says it itself and hands
// its caller no failure: a caller reads a failure of this road as the account's, which this is not.

/** The route that takes a session's form from this page's origin. No host: the page's own. */
const ROUTE = "/common/accept-session";

/** The longest the node is asked to know the browser by this post, in seconds: what a visit to the vault's page is good for. */
const VISIT_S = 600;

/** What the page says where the post is not answered 200. */
const NOT_REACHED = "Could not reach the network.";

/**
 * How the form is posted. The page's origin is said with it whatever policy the document goes by (the route takes
 * the form from this origin alone, and a post under `no-referrer` says none); this browser's cookies go with it and
 * the one the answer sets is kept.
 */
export interface PostInit {
    method: "POST";
    credentials: "same-origin";
    referrerPolicy: "strict-origin-when-cross-origin";
    headers: { "Content-Type": "application/x-www-form-urlencoded" };
    body: string;
}

/** The page's doings. `Kept`: what `keep` hands on to the two after it; `Told`: what the vault answered. */
export interface Doings<Kept, Told> {
    /** The session the visitor signed in with: its token, and when that ends (seconds since the epoch). */
    session: { token: string; exp: number };
    /** The time now, in milliseconds. */
    now: () => number;
    /** One request, made: what it was answered with. Rejects where it was not answered. */
    post: (address: string, init: PostInit) => Promise<{ status: number }>;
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
}

const form = (session: { token: string; exp: number }, nowMs: number): string =>
    new URLSearchParams({
        token: session.token,
        // (Digits alone: a token that has ended is posted with nothing, not with less.)
        maxAge: String(Math.max(0, Math.min(VISIT_S, session.exp - Math.floor(nowMs / 1000)))),
        path: "/",
        visitorOnly: "1",
        ifNoVisitor: "1",
    }).toString();

/** Whether the node took the post: answered 200, and nothing else. */
const taken = async <Kept, Told>(doing: Doings<Kept, Told>): Promise<boolean> => {
    try {
        const answer = await doing.post(ROUTE, {
            method: "POST",
            credentials: "same-origin",
            referrerPolicy: "strict-origin-when-cross-origin",
            headers: { "Content-Type": "application/x-www-form-urlencoded" },
            body: form(doing.session, doing.now()),
        });
        return answer.status === 200;
    } catch {
        return false;
    }
};

/**
 * The step. It ends when the tab has been sent, or with what `keep` or `tell` threw: that is the caller's, as where
 * there is no post. While the post is not taken it does not end: the screen's press is waited for, and one press is
 * one more post however often it is pressed.
 */
export const visitorFirst = async <Kept, Told>(doing: Doings<Kept, Told>): Promise<void> => {
    while (!(await taken(doing))) {
        await new Promise<void>((pressed) =>
            doing.says(NOT_REACHED, () => {
                doing.waiting();
                pressed();
            }),
        );
    }
    const kept = await doing.keep();
    const told = await doing.tell(kept);
    doing.leave(kept, told);
};
