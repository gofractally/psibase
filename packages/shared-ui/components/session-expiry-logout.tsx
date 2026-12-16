import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";

import { useLogout } from "@shared/hooks/use-logout";
import { isSessionExpiredError } from "@shared/lib/session-expired";
import { toast } from "@shared/shadcn/ui/sonner";

/** Logs out the current user when a query or mutation fails because their session expired. */
export const SessionExpiryLogout = () => {
    const queryClient = useQueryClient();
    const loggingOut = useRef(false);
    const { mutate: logout } = useLogout({
        onSuccess: () => {
            toast.error("Your session expired. Log in again.");
            queryClient.resetQueries();
        },
        onSettled: () => {
            loggingOut.current = false;
        },
    });

    useEffect(() => {
        const onError = (error: unknown) => {
            if (loggingOut.current || !isSessionExpiredError(error)) return;
            loggingOut.current = true;
            logout();
        };
        const unsubscribeQueries = queryClient
            .getQueryCache()
            .subscribe((event) => {
                if (event.type === "updated" && event.action.type === "error") {
                    onError(event.action.error);
                }
            });
        const unsubscribeMutations = queryClient
            .getMutationCache()
            .subscribe((event) => {
                if (event.type === "updated" && event.action.type === "error") {
                    onError(event.action.error);
                }
            });
        return () => {
            unsubscribeQueries();
            unsubscribeMutations();
        };
    }, [queryClient, logout]);

    return null;
};
