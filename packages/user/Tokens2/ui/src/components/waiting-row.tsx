import type { RowAction, WaitingRow } from "@/lib/plugin";

import { Link } from "react-router-dom";

import { Said } from "@/components/said";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

/**
 * A waiting row's amount ("5.0000 Token #3") in its two parts, the figure
 * and the token's name: the row gives no name of its own, and a figure
 * has no space in it.
 */
const parts = (amount: string): [string, string] => {
    const at = amount.indexOf(" ");
    return at > 0 ? [amount.slice(0, at), amount.slice(at + 1)] : [amount, ""];
};

export const keyOf = ({ transfer: t }: WaitingRow) =>
    `${t.token_id}/${t.creditor}/${t.debitor}/${t.tag}`;

/**
 * One transfer that waits, as the plugin says it: who sent whom, how
 * much of what, what the sender wrote (as written), what there is to know
 * before deciding, and a button for each thing that can be done.
 */
export const Waiting = ({
    row,
    showToken,
    busy,
    onAction,
}: {
    row: WaitingRow;
    /** Name the token: off on a token's own screen. */
    showToken: boolean;
    busy?: boolean;
    onAction: (action: RowAction) => void;
}) => {
    const { transfer, shown } = row;
    const [figure, token] = parts(shown.amount);
    return (
        <div
            className="bg-muted rounded-2xl px-3.5 py-3"
            data-testid="waiting"
            data-token={transfer.token_id}
        >
            <div className="text-sm">
                <b>
                    <Said text={shown.what} names={shown.names} />
                </b>{" "}
                <b className="tabular-nums">{figure}</b>
                {showToken && token && (
                    <>
                        {" "}
                        <Link
                            to={`/token/${transfer.token_id}`}
                            className="font-semibold hover:underline"
                        >
                            {token}
                        </Link>
                    </>
                )}
            </div>
            {transfer.memo && (
                <div
                    className="text-muted-foreground mt-0.5 text-xs"
                    data-testid="pending-memo"
                >
                    “{transfer.memo}”
                </div>
            )}
            {shown.detail && <div className="mt-1 text-xs">{shown.detail}</div>}
            {shown.status && (
                <div className="mt-1 text-xs">
                    <Said text={shown.status} names={shown.names} />
                </div>
            )}
            <div className="mt-2.5 flex flex-wrap gap-2">
                {shown.actions.map((action) => (
                    <Button
                        key={action.label}
                        size="sm"
                        variant={
                            action.primary && transfer.incoming
                                ? "default"
                                : "secondary"
                        }
                        className={cn(
                            "rounded-xl",
                            action.primary &&
                                transfer.incoming &&
                                "bg-indigo-500 text-white hover:bg-indigo-500/90",
                        )}
                        disabled={busy}
                        onClick={() => onAction(action)}
                    >
                        {action.label}
                    </Button>
                ))}
            </div>
        </div>
    );
};
