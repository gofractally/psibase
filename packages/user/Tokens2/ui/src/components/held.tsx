import type { AccountRow } from "@/lib/plugin";
import type { Wallet } from "@/lib/schemas";

import { siblingUrl } from "@psibase/common-lib";

import { HeldRow, ownWithdrawal } from "@/components/held-row";
import { isBalance } from "@/components/token-list";

import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";

// What is the user's and is not in the balance they spend from: what
// somebody else keeps for them (a deposit at an exchange, fuel at the
// resource service) and what they set apart themselves. Each is one of
// the plugin's account rows, drawn as it says it: the amount, who keeps
// it, how it comes back, and what can be done.

/**
 * The user's accounts other than their balances, of one token or of all.
 * Shown only when there is any.
 */
export const HeldForYou = ({
    accounts,
    wallet,
    tokenId,
}: {
    accounts: readonly AccountRow[];
    /** The raw rows: what of the user's own keeping can be taken back. */
    wallet: Wallet;
    tokenId?: number;
}) => {
    // The write is the legacy plugin's, as before, with what the row's
    // action carries.
    const withdraw = usePluginFunctionMutation(tokens2.transfer.withdraw, {
        toast: {
            loading: "Withdrawing",
            success: "It is in your balance",
            error: "Could not withdraw",
        },
    });
    const rows = accounts.filter(
        (row) =>
            !isBalance(row) &&
            (tokenId === undefined || row.token.id === tokenId),
    );
    if (rows.length === 0) return null;
    return (
        <section className="space-y-2.5 px-3.5 pb-3" data-testid="held-for-you">
            {rows.map((row) => {
                // The user's own sub-account: all of it back into the
                // balance, with the same write as before the port.
                const own = ownWithdrawal(row, wallet.heldForMe);
                return (
                    <HeldRow
                        key={row.route}
                        row={row}
                        showToken={tokenId === undefined}
                        sites={
                            // A keeper is an app: its name leads to its site.
                            row.keeper
                                ? { [row.keeper]: siblingUrl(null, row.keeper) }
                                : undefined
                        }
                        busy={withdraw.isPending}
                        onWithdraw={
                            row.keeper
                                ? ({ draft }) =>
                                      withdraw.mutate([
                                          draft.token,
                                          draft.account,
                                          Number(draft.type_text),
                                          draft.tag,
                                          draft.amount,
                                      ])
                                : undefined
                        }
                        onTakeBack={
                            own
                                ? () =>
                                      withdraw.mutate([
                                          own.tokenId,
                                          own.custodian,
                                          own.kind,
                                          own.tag,
                                          own.amount,
                                      ])
                                : undefined
                        }
                    />
                );
            })}
        </section>
    );
};
