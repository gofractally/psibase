import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

import { type Command, give, isAccountChanged } from "@/lib/commands";

import { needsUser } from "@psibase/common-lib";

import { type MutationOptions } from "@shared/hooks/plugin-function";
import { toast } from "@shared/shadcn/ui/sonner";

import { useWallet } from "./use-wallet";

type ToastId = number | string;

/**
 * What a page does when a command was refused because the wallet is no
 * longer the account the page shows: the refusal's own words are shown
 * where the command's result shows (by whoever gave it), and everything
 * the page read is read again, starting with who is signed in, so that it
 * draws itself as the account the wallet is now. Nothing is sent again:
 * what was typed was typed as the other account.
 *
 * Returns whether `error` was that refusal.
 */
export const useAccountChanged = () => {
    const client = useQueryClient();
    return useCallback(
        (error: unknown) => {
            if (!isAccountChanged(error)) return false;
            void client.resetQueries();
            return true;
        },
        [client],
    );
};

/**
 * One of the wallet's commands (lib/commands.ts), given as the account
 * this page was drawn for (`useWallet`: the one whose wallet the page
 * shows), with the notices of every action of the wallet: what is being
 * done, that it was done, or why it was not.
 */
export const useCommand = <P extends unknown[]>(
    command: Command<P>,
    options: MutationOptions<P> = {},
) => {
    // The account of the page that holds the form: fixed by what was
    // drawn, not asked for again when the form is sent.
    const { user } = useWallet();
    const accountChanged = useAccountChanged();

    return useMutation<unknown, Error, P, ToastId>({
        ...options,
        mutationKey: ["command", command.method],
        mutationFn: (params: P) => give(user, command, params),

        onMutate: (variables, context) => {
            options.onMutate?.(variables, context);
            return toast.loading(options.toast?.loading);
        },

        onError: (err, variables, toastId, context) => {
            options.onError?.(err, variables, toastId, context);
            // ANOTHER APP NEEDS THE PERSON FIRST (the Files app, before
            // the wallet may keep an icon there): not a failure. Whoever
            // gave the command shows that app's sentence and its one
            // button (`onError`); nothing is said here.
            if (needsUser(err)) {
                toast.dismiss(toastId);
                return;
            }
            if (options.toast) {
                toast.error(options.toast.error, {
                    description: err.message,
                    id: toastId,
                });
            }
            if (!accountChanged(err))
                console.error("The wallet's command failed:", {
                    command: command.method,
                    error: err,
                });
        },

        onSuccess: (data, variables, toastId, context) => {
            options.onSuccess?.(data, variables, toastId, context);
            if (options.toast) {
                toast.success(options.toast.success, { id: toastId });
            }
        },
    });
};
