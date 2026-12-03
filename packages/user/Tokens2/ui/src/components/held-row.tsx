import type { AccountRow, RowAction } from "@/lib/plugin";
import type { Held } from "@/lib/schemas";

import { Link } from "react-router-dom";

import { Said } from "@/components/said";

import { custodyLink } from "@/lib/request-link";

import { Button } from "@shared/shadcn/ui/button";

/** The type the resource service holds fuel in. */
const FUEL = 2;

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

/**
 * What the user set apart themselves (a sub-account: they are its keeper)
 * and can take back: the raw row of it, from which all of it goes back
 * into the balance, now. `null`: the row is somebody else's keeping (its
 * actions are the plugin's), it is empty, or it cannot be taken back.
 *
 * The plugin offers a sub-account its forms ("Put in", "Take out"), which
 * this page does not have yet; until it has them (slice 3) the row keeps
 * the one action it always had here.
 */
export const ownWithdrawal = (
    row: AccountRow,
    held: readonly Held[],
): Held | null => {
    const { address } = row;
    if (row.keeper || address.trustee !== address.beneficiary) return null;
    const found = held.find(
        (h) =>
            h.custodian === address.trustee &&
            h.tokenId === row.token.id &&
            h.kind === address.kind &&
            h.tag === address.tag,
    );
    return found && found.withdrawable && /[1-9]/.test(found.amount)
        ? found
        : null;
};

/**
 * One account that is not the balance. `onWithdraw`: takes all of it
 * back, now, as the row's action says. `onTakeBack`: the same for the
 * user's own sub-account, which has no such action of the plugin's.
 */
export const HeldRow = ({
    row,
    showToken,
    sites,
    busy,
    onWithdraw,
    onTakeBack,
}: {
    row: AccountRow;
    /** Name the token: off on a token's own screen. */
    showToken: boolean;
    /** The site of the keeper, which is an app: its name leads there. */
    sites?: Readonly<Record<string, string>>;
    busy?: boolean;
    onWithdraw?: (action: RowAction) => void;
    onTakeBack?: () => void;
}) => {
    const { shown } = row;
    // The second thing said of it. Of what a KEEPER holds, the plugin's
    // words for now name the account's type by its NUMBER ("account type
    // 16"): the words for that are still to be chosen (the cases list
    // them as `not_held_yet`), and a number is not shown in their place.
    // Fuel has its word, as it always had on this page.
    const said = row.keeper && row.address.kind !== FUEL ? "" : shown.detail;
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
                <span className="tabular-nums">{shown.figure}</span>
                {showToken && ` ${row.token_name}`} ·{" "}
                {row.keeper ? (
                    <Said text={row.group} names={shown.names} sites={sites} />
                ) : (
                    shown.what
                )}
                {said && (
                    <span className="text-muted-foreground font-normal">
                        {" "}
                        · {said}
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
            {onTakeBack && (
                <Button
                    size="sm"
                    variant="secondary"
                    className="mt-2 rounded-xl"
                    disabled={busy}
                    onClick={onTakeBack}
                >
                    Withdraw
                </Button>
            )}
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
