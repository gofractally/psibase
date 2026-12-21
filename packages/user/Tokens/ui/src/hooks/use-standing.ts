import { useMutation } from "@tanstack/react-query";
import { z } from "zod";

import { permissionsQuery } from "@/generated/permissions.pql";
import { numbered } from "@/lib/live";
import { callWalletAs } from "@/lib/plugin";
import { zStandingPermission } from "@/lib/schemas";

import { useLiveQuery } from "./use-live-query";

import { toast } from "@shared/shadcn/ui/sonner";

// STANDING PERMISSIONS ARE KEPT BY THE WALLET'S CLIENT PLUGIN: the same
// records a payment another app asks for is counted against
// (`request_payment`). They are read as a live query (the plugin answers
// it again when a permission changed, whoever changed it) and changed as
// the account the page shows.

/** A change that makes no transaction: said by a toast, like the others. */
const useChange = <P extends unknown[]>(
    user: string,
    change: (...params: P) => Promise<unknown>,
    words: { loading: string; success: string; error: string },
    onSuccess?: () => void,
) => {
    return useMutation({
        mutationFn: (params: P) => {
            const done = change(...params);
            toast.promise(done, {
                loading: words.loading,
                success: words.success,
                error: (error: unknown) =>
                    error instanceof Error && error.message
                        ? `${words.error}: ${error.message}`
                        : words.error,
            });
            return done;
        },
        onSuccess: () => onSuccess?.(),
    });
};

/**
 * What the signed-in user lets apps take from their balance without being
 * asked each time: a live query, open while a page shows it.
 */
export const useStanding = (user: string) =>
    useLiveQuery("permissions", permissionsQuery, user !== "" ? {} : undefined, user, (data) =>
        data.permissions
            ? z.array(zStandingPermission).parse(data.permissions.edges.map((edge) => numbered(edge.node)))
            : undefined,
    );

/** Saves what the user allowed an app on the wallet's own page. */
export const useAllowStanding = (user: string, onSuccess?: () => void) =>
    useChange(
        user,
        (app: string, token: number, each: string, total: string, days: number) =>
            callWalletAs(user, "allow", { app, token, each, total, days }),
        { loading: "Saving", success: "Allowed", error: "Could not save" },
        onSuccess,
    );

/** Takes a permission back. */
export const useRevokeStanding = (user: string) =>
    useChange(
        user,
        (app: string, token: number) => callWalletAs(user, "revoke", { app, token }),
        {
            loading: "Taking it back",
            success: "Taken back",
            error: "Could not take it back",
        },
    );
