import { useQuery, useQueryClient } from "@tanstack/react-query";
import { z } from "zod";

import QueryKey from "@/lib/query-keys";
import { zStandingPermission } from "@/lib/schemas";

import {
    callPluginFunction,
    tokens2,
    usePluginFunctionMutation,
} from "@shared/lib/plugins";

/**
 * What the signed-in user lets apps take from their balance without being
 * asked each time. It is kept by the wallet's plugin in this browser, so
 * nothing on the chain says when it changes: it is read when a page that
 * shows it opens, and again after this page changes it.
 */
export const useStanding = (user: string) =>
    useQuery({
        queryKey: QueryKey.standing(user),
        queryFn: async () =>
            z
                .array(zStandingPermission)
                .parse(await callPluginFunction(tokens2.standing.all, [])),
        staleTime: 0,
    });

/** Saves what the user allowed an app on the wallet's own page. */
export const useAllowStanding = (user: string, onSuccess?: () => void) => {
    const queryClient = useQueryClient();
    return usePluginFunctionMutation(tokens2.standing.allow, {
        toast: {
            loading: "Saving",
            success: "Allowed",
            error: "Could not save",
        },
        onSuccess: () => {
            void queryClient.invalidateQueries({
                queryKey: QueryKey.standing(user),
            });
            onSuccess?.();
        },
    });
};

/** Takes a permission back. */
export const useRevokeStanding = (user: string) => {
    const queryClient = useQueryClient();
    return usePluginFunctionMutation(tokens2.standing.revoke, {
        toast: {
            loading: "Taking it back",
            success: "Taken back",
            error: "Could not take it back",
        },
        onSuccess: () =>
            void queryClient.invalidateQueries({
                queryKey: QueryKey.standing(user),
            }),
    });
};
