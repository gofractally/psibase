import type { Total } from "@/lib/plugin";
import type { TokenState } from "@/lib/schemas";

/**
 * What happens to a token when somebody sends the user some: the page's
 * own copy of the client plugin's three sentences (`show::arrival`), for
 * a token the plugin does not list among the user's (they hold none of
 * it): its screen still says the rule and leads to where it is changed.
 * The shared cases hold these to the plugin's text
 * (src/view-cases.test.tsx).
 */
export const ARRIVAL: Record<TokenState, string> = {
    ask: "Arrives after you accept",
    accept: "Goes straight into your balance",
    reject: "Refused: a transfer to you fails",
};

/**
 * A token's figures at a glance, across a wide window: what of it is the
 * user's without being in the balance (what waits for them, what they
 * sent that still waits, what others hold for them), and what happens to
 * what they are sent. Each of the three is a figure over what it is a
 * figure of, in the plugin's words and order (`AccountRow.totals`), and
 * is shown only if there is some; each is listed in full further down
 * the screen. The row's status sentence is not a figure and is not drawn
 * here.
 */
export const TokenFigures = ({
    totals,
    arrival,
    onChange,
}: {
    /** The totals of the user's balance of the token; none for a token the plugin does not list. */
    totals: readonly Total[];
    /** What happens to what the user is sent, in words. */
    arrival: string;
    /** Opens where the arrival rule is changed. */
    onChange: () => void;
}) => (
    <div
        className="mx-7 mb-4 flex flex-wrap gap-2.5"
        data-testid="token-figures"
    >
        {totals.map((total) => (
            <div
                key={total.what}
                className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs"
            >
                <b className="block text-sm tabular-nums">{total.figure}</b>
                <span className="text-muted-foreground">{total.what}</span>
            </div>
        ))}
        <div className="bg-muted/60 rounded-2xl px-3.5 py-2 text-xs">
            <b className="block text-sm">{arrival}</b>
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
