// A TOKEN'S PUBLIC TOTALS (gofractally/psibase#2470), as the wallet's
// plugin answers them and as a page says them. The plugin writes the
// amounts with the token's decimal places; this file only words them.
import { z } from "zod";

import { formatAmount } from "./decimal";

export const zTokenStats = z.object({
    /** Movements after which the tokens were another account's, and how much they moved. */
    transfers: z.string(),
    volume: z.string(),
    /** Movements into or out of an app's keeping (the same account's tokens), and how much. */
    custody_moves: z.string(),
    custody_volume: z.string(),
    /** The accounts whose own balance of the token is not zero. */
    holders: z.number().int(),
    issued: z.string(),
    retired: z.string(),
    day: z.number().int(),
});
export type TokenStats = z.infer<typeof zTokenStats>;

/** A count in groups of three: "1,204". */
const count = (digits: string) => formatAmount(digits);

/** The lines of a token's use, each a label and a figure, in the order the page lists them. */
export const useLines = (stats: TokenStats): { key: string; label: string; value: string }[] => [
    { key: "holders", label: "Accounts holding it", value: count(String(stats.holders)) },
    { key: "transfers", label: "Transfers between accounts", value: count(stats.transfers) },
    { key: "volume", label: "Amount transferred", value: formatAmount(stats.volume) },
    {
        key: "custody",
        label: "Moved into or out of an app\u2019s keeping",
        value: `${count(stats.custody_moves)} ${stats.custody_moves === "1" ? "time" : "times"}, ${formatAmount(stats.custody_volume)}`,
    },
];

/** What the (i) beside "How much it is used" says. */
export const USE_EXPLAINED =
    "These are exact totals since the token was created, and anyone can see them. A transfer is counted when tokens become another account\u2019s. Tokens that stay the same account\u2019s and go into an app\u2019s keeping, or come out of it, are counted apart. An account holds the token when its own balance is not zero.";
