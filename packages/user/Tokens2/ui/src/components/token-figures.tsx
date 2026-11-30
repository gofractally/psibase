import type { TokenInfo, Wallet } from "@/lib/schemas";

import { formatAmount, isZero, sumAmounts } from "@/lib/decimal";
import { stateOf } from "@/lib/wallet";

/** What happens to this token when somebody sends the user some. */
const ARRIVAL = {
    ask: "Arrives after you accept",
    accept: "Goes straight into your balance",
    reject: "Refused: a transfer to you fails",
};

/**
 * A token's figures at a glance, across a wide window: what of it is the
 * user's without being in the balance (what waits for them, what they
 * sent that still waits, what others hold for them), and what happens to
 * what they are sent. Each of the three is shown only if there is some,
 * as on the token's row; each is listed in full further down the screen.
 */
export const TokenFigures = ({
    wallet,
    user,
    token,
    onChange,
}: {
    wallet: Wallet;
    user: string;
    token: TokenInfo;
    /** Opens where the arrival rule is changed. */
    onChange: () => void;
}) => {
    const of = (amounts: string[]) => sumAmounts(amounts, token.precision);
    const here = wallet.pending.filter((p) => p.tokenId === token.id);
    const figures = [
        {
            amount: of(
                here.filter((p) => p.debitor === user).map((p) => p.amount),
            ),
            what: "waiting for you",
        },
        {
            amount: of(
                here.filter((p) => p.creditor === user).map((p) => p.amount),
            ),
            what: "waiting for others to accept",
        },
        {
            amount: of(
                wallet.heldForMe
                    .filter((h) => h.tokenId === token.id)
                    .map((h) => h.amount),
            ),
            what: "held for you by others",
        },
    ].filter((f) => !isZero(f.amount));

    return (
        <div
            className="mx-7 mb-4 flex flex-wrap gap-2.5"
            data-testid="token-figures"
        >
            {figures.map((f) => (
                <div
                    key={f.what}
                    className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs"
                >
                    <b className="block text-sm tabular-nums">
                        {formatAmount(f.amount)}
                    </b>
                    <span className="text-muted-foreground">{f.what}</span>
                </div>
            ))}
            <div className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs">
                <b className="block text-sm">
                    {ARRIVAL[stateOf(wallet, token.id)]}
                </b>
                <button
                    type="button"
                    onClick={onChange}
                    className="text-muted-foreground hover:text-foreground underline underline-offset-2"
                >
                    Change
                </button>
            </div>
        </div>
    );
};
