// The check window's words and rules (pure, tested); ./main.ts draws.
import type { ChainSeen } from "@/lib/plugin";
import { chainNameWords, providerWords, shortId } from "@/lib/words";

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

/** Where it would come from: the name that chain has proven here, and how this chain reaches it. Never its id alone. */
export const fromWords = (from: ChainSeen): string => {
    const name = chainNameWords(from.name, from.name_time);
    const provider = providerWords(from.provider);
    return from.same_name ? `From: ${provider} · id ${shortId(from.chain)} · ${name} (another network here uses the same name)` : `From: ${name} · ${provider}`;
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
export const postFrom = (asked: Asked, seq: string): string => `Sent as number ${seq}. ${fromWords(asked.from)}`;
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
