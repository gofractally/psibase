// The check window's words and rules (pure, tested); ./main.ts draws.
import type { ChainSeen } from "@/lib/plugin";
import { type Ask, type Post, askerOfSite, readMessage } from "@/lib/talk";
import { chainNameWords, providerWords } from "@/lib/words";

/** What this chain's bridge says of a transfer another chain's page asks about (the plugin's `Asked`). */
export type Asked = {
    ok: boolean;
    why: string;
    token_name: string;
    amount: string;
    receiver: string;
    sender: string;
    from: ChainSeen;
    here: string;
};

export const NOTHING_ASKED = "This window is opened by the bridge of another network, to check a transfer before it is sent and to receive it after. Nothing has asked yet.";
export const TOLD_WHICH = "It asked which network this is, to connect it there, and was told. Nothing is signed here. You can go back to it.";
export const NO_OPENER = "This window was not opened by another network's bridge. There is nothing to do here: close it.";
export const SIGN_IN_FIRST = "Sign in here to answer: the answer is given as you, on this network.";
export const FIRST_TIME = "You have not answered this site before. It learns from the answer whether that account can receive this here.";
/** What delivering costs the account signed in here, in a few words: said on the first-time screen. */
export const costWords = (user: string) => `It uses a little of ${user}'s resources here.`;
/**
 * WHO DELIVERS HERE: the account signed in on THIS network, which is not
 * the sender's account on the other one. Said before anything is
 * answered or received.
 */
export const youAre = (user: string, here: string) => `You are ${user} on ${here}. This account will deliver the transfer here.`;
/** Where the account here has another name than the sender has there: normal, and said. */
export const differs = (sender: string, there: string, user: string) =>
    `It was sent by ${sender} on ${there}. Here you are ${user}: each network has its own accounts, so that is normal.`;
export const whoDelivers = (now: { user: string; here: string; sender: string; there: string }): { you: string; differs: string } => ({
    you: now.user ? youAre(now.user, now.here) : "",
    differs: now.user && now.sender && now.sender !== now.user ? differs(now.sender, now.there, now.user) : "",
});

/** "Can alice send 10.00 CFE to bob here?" */
export const askWhat = (asked: Asked): string =>
    `Can ${asked.sender || "the sender"} send ${asked.amount} ${asked.token_name} to ${asked.receiver || "nobody"} here?`;

/**
 * WHERE IT WOULD COME FROM, in one plain line: the name that network has
 * confirmed here. Never its id as the label. Where another network here
 * uses the same name, the address this one is reached at tells them apart.
 */
export const fromWords = (from: ChainSeen): string => {
    if (!from.name) return from.provider ? `From ${from.provider}, whose name is not confirmed here yet` : "From a network whose name is not confirmed here yet";
    return from.same_name ? `From ${from.name} (${providerWords(from.provider)}; another network here uses the same name)` : `From ${from.name}`;
};
/** Behind the (i) beside it: when that name was confirmed, and what a name is worth. Empty: nothing to add. */
export const fromNote = (from: ChainSeen): string => {
    const said = chainNameWords(from.name, from.name_time);
    return from.name ? `This network ${said}. That is what it calls itself: a name does not say who runs it.` : "";
};

/** What the window says after answering. The reason stays in this window. */
export const answerWords = (asked: Asked, site: string, signedIn = true): string =>
    asked.ok
        ? `Yes: ${asked.receiver} can receive it here. Go back to ${site} to send.${signedIn ? "" : ` ${WAITS_FOR_AN_ACCOUNT}`}`
        : `No: ${asked.why}. ${site} was told no, and not why.`;

export const NO_ACCOUNT = "No account here? It can still be answered, and the tokens can still be sent.";
export const WAITS_FOR_AN_ACCOUNT = "Once sent, it arrives when someone with an account here opens it.";
export const POST_SIGN_IN = "Sign in to receive it here: it is received as you, on this network. Anyone with an account here can do it. Until someone does, it has not arrived.";

/**
 * WHAT THE QUESTION'S PART OF THE WINDOW SHOWS, from what is known.
 * Signed in: a site answered before is answered at once (nothing to
 * press); a site not answered before, on "Answer it". Not signed in:
 * "Sign in", or "Answer without an account" (a press each time: nothing
 * is remembered for nobody). Answered: the answer, and no button.
 */
export type AskView = { signIn: boolean; without: boolean; yes: boolean; first: string; note: string; kind: "good" | "bad" | "note" };
export const askView = (now: { starting: boolean; signedIn: boolean; known: boolean; answered: boolean | null; seen: Asked | null; site: string; user?: string }): AskView => {
    const nothing: AskView = { signIn: false, without: false, yes: false, first: "", note: "", kind: "note" };
    if (now.starting || !now.seen) return nothing;
    if (now.answered !== null) return { ...nothing, note: answerWords(now.seen, now.site, now.signedIn), kind: now.seen.ok ? "good" : "bad" };
    if (!now.signedIn) return { ...nothing, signIn: true, without: true, first: NO_ACCOUNT, note: SIGN_IN_FIRST };
    if (now.known) return nothing;
    return { ...nothing, yes: true, first: now.user ? `${FIRST_TIME} ${costWords(now.user)}` : FIRST_TIME };
};

/** "10.00 CFE for bob" */
export const postWhat = (asked: Asked): string => `${asked.amount} ${asked.token_name} for ${asked.receiver}`;
export const postFrom = (asked: Asked, seq: string): string => `${fromWords(asked.from)} · sent as number ${seq}`;
export const POSTING = "Receiving…";
export const RECEIVE_HERE = "Receive it here";

/** How many receipts this window posts by itself for one site in a day. */
export const BY_ITSELF_A_DAY = 20;
export const tooManyByItself = (site: string) => `This window has received ${BY_ITSELF_A_DAY} transfers for ${site} today without being pressed. Press “${RECEIVE_HERE}” for this one.`;
/**
 * WHETHER A TRANSFER HANDED OVER IS RECEIVED WITHOUT A PRESS HERE. Only
 * for a site this person has answered before on this network; and only
 * a transfer that is the person's own (they are its receiver, or its
 * sender by name) or the very one this window was asked about in this
 * session; and not more than `BY_ITSELF_A_DAY` for a site in a day. So
 * that a site cannot have a person pay to receive strangers' transfers
 * all day. "no": the button is there; "limit": the button and the sentence.
 */
export const byItself = (now: { signedIn: string; known: boolean; asked: Asked | null; answeredThis: boolean; today: number }): "yes" | "no" | "limit" => {
    if (!now.signedIn || !now.known || !now.asked) return "no";
    const own = now.asked.receiver === now.signedIn || now.asked.sender === now.signedIn;
    if (!own && !now.answeredThis) return "no";
    return now.today >= BY_ITSELF_A_DAY ? "limit" : "yes";
};
export const waitingProof = (site: string) => `Waiting for ${site}: a few seconds after it is sent.`;

/**
 * WHAT THE RECEIPT'S PART OF THE WINDOW SHOWS before a press. The button
 * works only with somebody signed in AND the proof in hand (the sending
 * page hands it over; this chain asks nobody outside for it).
 */
export type PostView = { go: boolean; signIn: boolean; note: string };
export const postView = (now: { starting: boolean; signedIn: boolean; proof: boolean; site: string }): PostView => {
    if (now.starting) return { go: false, signIn: false, note: "" };
    if (!now.signedIn) return { go: false, signIn: true, note: POST_SIGN_IN };
    if (!now.proof) return { go: false, signIn: false, note: waitingProof(now.site) };
    return { go: true, signIn: false, note: "" };
};
export const posted = (asked: Asked, by = ""): string => `${by ? `Delivered by ${by}` : "Arrived"}. ${asked.receiver} can take it into their balance here.`;
export const ALREADY = "It was received here already.";

/**
 * What the person must do where the relay app could not reach the
 * sending chain: the two hosts to allow. A page cannot ask yet.
 */
export const hostsToAllow = (provider: string): string =>
    `A page cannot ask you to allow a host yet. Until it can, allow relay.${provider} and merkle.${provider} for the bridge through the relay app in the terminal client, then press again.`;

/** A refusal without the kind in front of it. */
export const plainWords = (error: unknown): string => {
    const text = (error as Error)?.message ?? String(error);
    return text.replace(/^(not-allowed|no-provider|not-ready|no-channel|declined|refused|needs-user|plugin|chain): /, "");
};
export const isNotAllowed = (error: unknown): boolean => ((error as Error)?.message ?? String(error)).startsWith("not-allowed:");

/**
 * WHAT THE WINDOW HOLDS OF THE EXCHANGE, kept for this tab only so that
 * signing in (which leaves this document and comes back) loses nothing:
 * the site that asked, as the browser named it; what it asked; and,
 * under the dock, WHICH APP the other network's home page said its
 * messages are from. The dock says that once, in answer to the first
 * thing this window ever said: a document loaded later in the same
 * window is not told again, and without it kept would hear nothing more.
 */
export type Held = { site: string | null; ask: Ask | null; post: Post | null; answered: boolean | null; app: string };
/**
 * As text, for the tab's storage (which holds text and nothing else): a
 * proof in hand is written as hex THERE ONLY, and is bytes again as soon
 * as it is read back.
 */
export const writeHeld = (held: Held): string =>
    JSON.stringify({ ...held, post: held.post ? { ...held.post, proof: held.post.proof ? Array.from(held.post.proof, (b) => b.toString(16).padStart(2, "0")).join("") : null } : null });
/** What was kept, read back: only what is of the shapes this window writes; anything else is as if nothing were kept. */
export const readHeld = (kept: string | null): Held => {
    const nothing: Held = { site: null, ask: null, post: null, answered: null, app: "" };
    try {
        const held = JSON.parse(kept ?? "null") as Partial<Held> | null;
        if (!held || typeof held !== "object") return nothing;
        if (held.site !== null && !(typeof held.site === "string" && askerOfSite(held.site))) return nothing;
        const ask = held.ask ? readMessage(held.ask) : null;
        const stored = held.post as (Omit<Post, "proof"> & { proof: unknown }) | null | undefined;
        const proof = typeof stored?.proof === "string" && /^(?:[0-9a-f]{2})+$/.test(stored.proof) ? Uint8Array.from(stored.proof.match(/../g)!, (pair) => parseInt(pair, 16)) : null;
        const post = stored ? readMessage({ ...stored, proof }) : null;
        return {
            site: held.site ?? null,
            ask: ask?.type === "ask" ? ask : null,
            post: post?.type === "post" ? post : null,
            answered: typeof held.answered === "boolean" ? held.answered : null,
            app: typeof held.app === "string" && /^[a-z][a-z0-9-]{0,17}$/.test(held.app) ? held.app : "",
        };
    } catch {
        return nothing;
    }
};
