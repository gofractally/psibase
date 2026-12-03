import type { AccountRow, RowAction } from "@/lib/plugin";

import { Link } from "react-router-dom";

import { Said, figureOf } from "@/components/said";

import { custodyLink } from "@/lib/request-link";

import { Button } from "@shared/shadcn/ui/button";

/** The page that asks the rest of what a row's action needs (a form of its own). */
const formOf = (action: RowAction): { to: string; testid: string } | null => {
    const { draft } = action;
    const held = {
        tokenId: draft.token,
        custodian: draft.account,
        kind: Number(draft.type_text),
    };
    if (draft.kind === "deposit")
        return { to: custodyLink("deposit", held), testid: "held-deposit" };
    if (draft.kind === "withdraw")
        return {
            to: custodyLink("withdraw", held),
            testid: "held-withdraw-part",
        };
    // The forms of the user's own sub-accounts are not on this page yet.
    return null;
};

/** One account that is not the balance. `onWithdraw`: takes all of it back, now. */
export const HeldRow = ({
    row,
    showToken,
    sites,
    busy,
    onWithdraw,
}: {
    row: AccountRow;
    /** Name the token: off on a token's own screen. */
    showToken: boolean;
    /** The site of the keeper, which is an app: its name leads there. */
    sites?: Readonly<Record<string, string>>;
    busy?: boolean;
    onWithdraw?: (action: RowAction) => void;
}) => {
    const { shown } = row;
    const [figure, token] = figureOf(shown.amount, row.token_name);
    const now = shown.actions.filter((action) => !action.form);
    const forms = shown.actions.flatMap((action) => {
        const form = action.form ? formOf(action) : null;
        return form ? [{ action, ...form }] : [];
    });
    return (
        <div
            data-testid="held"
            data-route={row.route}
            className="rounded-2xl border border-dashed px-3.5 py-2.5 text-[13px]"
        >
            <div className="font-semibold">
                <span className="tabular-nums">{figure}</span>
                {showToken && token && ` ${token}`} ·{" "}
                {row.keeper ? (
                    <Said text={row.group} names={shown.names} sites={sites} />
                ) : (
                    shown.what
                )}
                {shown.detail && (
                    <span className="text-muted-foreground font-normal">
                        {" "}
                        · {shown.detail}
                    </span>
                )}
            </div>
            {shown.status && (
                <div className="text-muted-foreground">
                    <Said text={shown.status} names={shown.names} />
                </div>
            )}
            {onWithdraw &&
                now.map((action) => (
                    <Button
                        key={action.label}
                        size="sm"
                        variant="secondary"
                        className="mt-2 rounded-xl"
                        disabled={busy}
                        onClick={() => onWithdraw(action)}
                    >
                        {action.label}
                    </Button>
                ))}
            {forms.length > 0 && (
                <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1">
                    {forms.map(({ action, to, testid }) => (
                        <Link
                            key={testid}
                            className="underline underline-offset-2"
                            to={to}
                            data-testid={testid}
                        >
                            {action.label}
                        </Link>
                    ))}
                </div>
            )}
        </div>
    );
};
