import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { z } from "zod";

import { FIRST_PAGE, callWalletAs, camel } from "@/lib/plugin";
import QueryKey from "@/lib/query-keys";
import { zStandingPermission } from "@/lib/schemas";

import { toast } from "@shared/shadcn/ui/sonner";

// STANDING PERMISSIONS ARE KEPT BY THE WALLET'S CLIENT PLUGIN: the same
// records a payment another app asks for is counted against
// (`request_payment`). They are read and changed as the account the page
// shows.

/** A page of them, as the plugin answers a list. */
const zPermissions = z.object({
    edges: z.array(z.object({ node: z.unknown() })),
});

/** A change that makes no transaction: said by a toast, like the others. */
const useChange = <P extends unknown[]>(
    user: string,
    change: (...params: P) => Promise<unknown>,
    words: { loading: string; success: string; error: string },
    onSuccess?: () => void,
) => {
    const queryClient = useQueryClient();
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
        onSuccess: () => {
            void queryClient.invalidateQueries({
                queryKey: QueryKey.standing(user),
            });
            onSuccess?.();
        },
    });
};

/**
 * What the signed-in user lets apps take from their balance without being
 * asked each time: read when a page that shows it opens, and again after
 * this page changes it.
 */
export const useStanding = (user: string) =>
    useQuery({
        queryKey: QueryKey.standing(user),
        queryFn: async () =>
            z.array(zStandingPermission).parse(
                zPermissions
                    .parse(await callWalletAs(user, "permissions", { page: FIRST_PAGE }))
                    .edges.map((edge) => camel(edge.node)),
            ),
        staleTime: 0,
    });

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
