import type { Draft, Form, GroupRow, RowAction } from "@/lib/groups";

import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useNavigate } from "react-router-dom";

import { commands, give } from "@/lib/commands";
import { zReceipt } from "@/lib/groups";
import QueryKey from "@/lib/query-keys";
import { FROM_WALLET } from "@/lib/request-link";

import { toast } from "@shared/shadcn/ui/sonner";

import { useAccountChanged } from "./use-command";
import { askForm, linkTo } from "./use-groups";

/**
 * What the wallet has a PAGE of its own for: adding to what a keeper
 * holds and taking a part of it back (pages/custody.tsx: who the keeper
 * is, its terms as read, what to check before depositing). A row's
 * action of these kinds that asks something first opens that page, by
 * the address the plugin writes for its draft; every other form is a
 * dialog over the token's screen.
 */
const HAS_A_PAGE = new Set(["deposit", "withdraw"]);

/** What is asked of the user before a row's action is done. */
export type Asking = { row: GroupRow; action: RowAction; form: Form };

/**
 * DOING WHAT A ROW OF A TOKEN'S GROUPS OFFERS. An action is the plugin's
 * draft: where the plugin says something is asked first (`form`), the
 * form is shown (`asking`, for `RowActionDialog`) and what the user typed
 * goes into the draft; then the plugin does it (`place`), as the account
 * this page was drawn for. The notices are the form's own words and the
 * receipt's sentence. Afterwards everything read of the token is read
 * again, and `onDone` is told what was done.
 */
export const useRowActions = (
    user: string,
    tokenId: number,
    onDone?: (draft: Draft) => void,
) => {
    const client = useQueryClient();
    const navigate = useNavigate();
    const accountChanged = useAccountChanged();
    const [asking, setAsking] = useState<Asking | null>(null);
    const [busy, setBusy] = useState(false);

    const again = useCallback(() => {
        const keys = [
            QueryKey.groups(user, tokenId),
            QueryKey.figures(user),
            QueryKey.addressHistoryOf(user, tokenId),
            QueryKey.acceptance(user, tokenId),
            // Whatever was done cost fuel, and adding fuel changed it.
            QueryKey.fuel(user),
        ];
        for (const queryKey of keys) void client.invalidateQueries({ queryKey });
    }, [client, user, tokenId]);

    const place = useCallback(
        async (draft: Draft, form: Form) => {
            setBusy(true);
            const id = toast.loading(form.doing || form.action);
            try {
                const receipt = zReceipt.safeParse(
                    await give(user, commands.place, [draft]),
                );
                toast.success(form.done || form.action, {
                    id,
                    description: receipt.success
                        ? (receipt.data.text ?? undefined)
                        : undefined,
                });
                setAsking(null);
                again();
                onDone?.(draft);
            } catch (error) {
                toast.error(form.failed || "It could not be done", {
                    id,
                    description: (error as Error).message,
                });
                if (!accountChanged(error))
                    console.error("A row's action failed:", { draft, error });
            } finally {
                setBusy(false);
            }
        },
        [user, again, onDone, accountChanged],
    );

    /** A row's action was pressed: its form, or the thing itself. */
    const act = useCallback(
        async (row: GroupRow, action: RowAction) => {
            setBusy(true);
            try {
                if (action.form && HAS_A_PAGE.has(action.draft.kind)) {
                    // (The wallet's own press: the page does not say a link filled it.)
                    navigate(await linkTo(user, action.draft), {
                        state: FROM_WALLET,
                    });
                    setBusy(false);
                    return;
                }
                // The plugin's form for the draft: what it asks, and the
                // words of its notices (also of an action that asks nothing).
                const form = await askForm(user, action.draft);
                if (action.form) {
                    setAsking({ row, action, form });
                    setBusy(false);
                    return;
                }
                await place(action.draft, form);
            } catch (error) {
                toast.error("It could not be done", {
                    description: (error as Error).message,
                });
                accountChanged(error);
                setBusy(false);
            }
        },
        [user, place, accountChanged, navigate],
    );

    return { asking, busy, act, place, close: () => setAsking(null), again };
};
