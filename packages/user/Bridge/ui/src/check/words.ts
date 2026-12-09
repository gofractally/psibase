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

export const NOTHING_ASKED = "This window is opened by the bridge of another chain, to check a transfer before it is sent and to receive it after. Nothing has asked yet.";
export const NO_OPENER = "This window was not opened by another chain's bridge. There is nothing to do here: close it.";
export const SIGN_IN_FIRST = "Sign in here to answer: the answer is given as you, on this chain.";
export const FIRST_TIME = "You have not answered this site before. It learns from the answer whether that account can receive this here.";

/** "Can alice send 10.00 CFE to bob here?" */
export const askWhat = (asked: Asked): string =>
    `Can ${asked.sender || "the sender"} send ${asked.amount} ${asked.token_name} to ${asked.receiver || "nobody"} here?`;

/** Where it would come from: the name that chain has proven here, and how this chain reaches it. Never its id alone. */
export const fromWords = (from: ChainSeen): string => {
    const name = chainNameWords(from.name, from.name_time);
    const provider = providerWords(from.provider);
    return from.same_name ? `From: ${provider} · id ${shortId(from.chain)} · ${name} (another chain here uses the same name)` : `From: ${name} · ${provider}`;
};

/** What the window says after answering. The reason stays in this window. */
export const answerWords = (asked: Asked, site: string): string =>
    asked.ok
        ? `Yes: ${asked.receiver} can receive it here. Go back to ${site} to send.`
        : `No: ${asked.why}. ${site} was told no, and not why.`;

/** "10.00 CFE for bob" */
export const postWhat = (asked: Asked): string => `${asked.amount} ${asked.token_name} for ${asked.receiver}`;
export const postFrom = (asked: Asked, seq: string): string => `Sent as number ${seq}. ${fromWords(asked.from)}`;
export const POSTING = "Posting…";
export const posted = (asked: Asked): string => `Posted. ${asked.receiver}'s wallet here shows it as held for them by the bridge.`;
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
