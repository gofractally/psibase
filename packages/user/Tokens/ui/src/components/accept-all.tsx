import type { Wallet } from "@/lib/schemas";

import { useState } from "react";

import { Said } from "@/components/balance-groups";

import { useAccountChanged } from "@/hooks/use-command";
import { type AcceptAllVerb, acceptAllLabel, acceptable } from "@/lib/accept-all";
import { commands, give } from "@/lib/commands";
import { type Form, zForm, zReceipt } from "@/lib/groups";
import { thisApp } from "@/lib/host";

import { account } from "@psibase/common-lib";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { toast } from "@shared/shadcn/ui/sonner";

/**
 * "ACCEPT ALL" (gofractally/psibase#2549): one button over the transfers
 * that wait for the user, which accepts them in ONE transaction. The same
 * piece on Activity (every token) and on a token's own screen (`tokenId`:
 * that token's rows only).
 *
 * The button is there when two or more can be taken (lib/accept-all.ts),
 * and says it with the verb of the rows of the screen it is on (`verb`:
 * "Accept" on Activity, "Claim" on a token's screen).
 * A press asks the plugin for ITS approval (`accept_all_form`): how many
 * transfers and the total of each token, in the plugin's words, with what
 * stays listed where there are more than one transaction takes. Only
 * "Accept all" there sends anything (`accept_all`). The plugin then says
 * each taken row is being accepted (its `settling`), and the rows go when
 * the transaction's events reach it: NOTHING IS READ AGAIN FROM THE NODE
 * here, and nothing is marked by this page.
 */
export const AcceptAll = ({
    wallet,
    user,
    tokenId,
    verb,
}: {
    wallet: Wallet;
    user: string;
    tokenId?: number;
    verb: AcceptAllVerb;
}) => {
    const [asking, setAsking] = useState<Form | null>(null);
    const [busy, setBusy] = useState(false);
    const accountChanged = useAccountChanged();
    const label = acceptAllLabel(acceptable(wallet, user, tokenId).length, verb);
    const token = tokenId ?? 0;

    const ask = async () => {
        setBusy(true);
        try {
            setAsking(
                zForm.parse(
                    await account.callAs(user, thisApp(), "accept_all_form", { token }),
                ),
            );
        } catch (error) {
            toast.error("It could not be done", {
                description: (error as Error).message,
            });
            accountChanged(error);
        } finally {
            setBusy(false);
        }
    };

    const accept = async (form: Form) => {
        setBusy(true);
        const id = toast.loading(form.doing || form.action);
        try {
            const receipt = zReceipt.safeParse(
                await give(user, commands.acceptAll, [token]),
            );
            toast.success(form.done || form.action, {
                id,
                description: receipt.success
                    ? (receipt.data.text ?? undefined)
                    : undefined,
            });
            setAsking(null);
        } catch (error) {
            // (Nothing was accepted: one transaction, all or none. The
            // list is the plugin's, and is as it was.)
            toast.error(form.failed || "It could not be done", {
                id,
                description: (error as Error).message,
            });
            if (!accountChanged(error))
                console.error("Accepting the waiting transfers failed:", error);
            setAsking(null);
        } finally {
            setBusy(false);
        }
    };

    return (
        <>
            {label && (
                <Button
                    size="sm"
                    className="rounded-xl bg-indigo-500 text-white hover:bg-indigo-500/90"
                    disabled={busy}
                    data-testid="accept-all"
                    data-token={tokenId}
                    onClick={() => void ask()}
                >
                    {label}
                </Button>
            )}
            <Dialog
                open={asking !== null}
                onOpenChange={(open) => !open && !busy && setAsking(null)}
            >
                <DialogContent data-testid="accept-all-approval">
                    {asking && (
                        <>
                            <DialogHeader>
                                <DialogTitle data-testid="accept-all-title">
                                    {asking.title}
                                </DialogTitle>
                                {asking.note !== "" && (
                                    <DialogDescription>
                                        <Said text={asking.note} names={asking.names} />
                                    </DialogDescription>
                                )}
                            </DialogHeader>
                            {asking.problem !== "" && (
                                <p
                                    className="text-destructive text-sm"
                                    data-testid="form-problem"
                                >
                                    <Said text={asking.problem} names={asking.names} />
                                </p>
                            )}
                            {asking.caution !== "" && (
                                <p
                                    className="text-sm text-amber-600 dark:text-amber-400"
                                    data-testid="accept-all-rest"
                                >
                                    <Said text={asking.caution} names={asking.names} />
                                </p>
                            )}
                            <DialogFooter>
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => setAsking(null)}
                                >
                                    Cancel
                                </Button>
                                <Button
                                    type="button"
                                    disabled={!asking.ready || busy}
                                    data-testid="accept-all-submit"
                                    onClick={() => void accept(asking)}
                                >
                                    {asking.action}
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </DialogContent>
            </Dialog>
        </>
    );
};
