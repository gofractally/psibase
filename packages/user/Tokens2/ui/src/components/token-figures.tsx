import type { AccountRow } from "@/lib/plugin";

/**
 * A token's balance at a glance, across a wide window, in the plugin's
 * words: what of it is the user's without being in the balance (what
 * waits for them, what they hold for others; and its totals: what they
 * sent that still waits, what others hold for them), each shown only if
 * there is some, and what happens to what they are sent. What waits and what is
 * kept elsewhere is listed in full further down the screen.
 */
export const TokenFigures = ({
    balance,
    onChange,
}: {
    /** The user's balance of the token, as the plugin lists it. */
    balance: AccountRow;
    /** Opens where the arrival rule is changed. */
    onChange: () => void;
}) => (
    <div
        className="mx-7 mb-4 flex flex-wrap gap-2.5"
        data-testid="token-figures"
    >
        {balance.shown.status && (
            <div className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs">
                <b className="block text-sm tabular-nums">
                    {balance.shown.status}
                </b>
            </div>
        )}
        {(balance.totals ?? []).map((total) => (
            <div
                key={total.what}
                className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs"
            >
                <b className="block text-sm tabular-nums">{total.figure}</b>
                <span className="text-muted-foreground">{total.what}</span>
            </div>
        ))}
        <div className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs">
            <b className="block text-sm">{balance.shown.detail}</b>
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
