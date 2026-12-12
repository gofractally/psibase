// The page's words for what the service or the client says.
import type { ClientPluginError } from "@psibase/common-lib";

/** The service's short refusals (the text's section 3 and A7), in a person's words. */
const REFUSALS: [string, string][] = [
    ["would cross", "That price would trade right away. Choose “Now”, or a price on your side of the market."],
    ["insufficient balance", "Not enough in your trading balance. Deposit first."],
    ["insufficient shares", "That is more than your share of the pool."],
    ["order too small", "That order is too small."],
    ["pool too small", "A pool needs more of both tokens than that."],
    ["nothing done", "Nothing to do: nothing would be traded, paid or placed."],
    ["too many orders", "You have 256 open orders, the most an account can have. Cancel one first."],
    ["zero amount", "The amount is zero."],
    ["bad price", "That price is outside the market's range."],
    ["no market", "There is no such market."],
    ["no order", "That order is gone."],
    ["not owner", "That order is gone."],
    ["same token", "A market needs two different tokens."],
    ["overflow", "That amount is too large."],
    ["bad side", "Choose buy or sell."],
];

export const refusalWords = (error: unknown): string => {
    const message = error instanceof Error ? error.message : String(error);
    for (const [text, words] of REFUSALS) if (message.includes(text)) return words;
    return message.replace(/^(chain|plugin|host): /, "");
};

/**
 * Another app (the wallet) needs the person's decision first: its own
 * sentence, and what to hand `plugin.proceed` when the person presses.
 * (The same reading as common-lib's `needsUser`, which this page cannot
 * import where it runs without the supervisor.)
 */
export const needsUser = (error: unknown): { app: string; sentence: string; hop: string } | null => {
    const e = error as Partial<ClientPluginError> | null;
    if (!e || !e.needs || typeof e.message !== "string") return null;
    const at = e.message.indexOf(": ", "needs-user: ".length);
    return { app: e.needs.app, hop: e.needs.hop, sentence: at < 0 ? e.message : e.message.slice(at + 2) };
};
