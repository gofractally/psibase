import { useMutation, useQuery } from "@tanstack/react-query";
import { useEffect } from "react";

import { supervisor } from "../lib/supervisor";
import { useCurrentUser } from "./use-current-user";

// An app is one account in every tab (gofractally/psibase#2328): the node
// knows the app's requests by one cookie for its host, which a switch
// replaces for all of its tabs at once. A tab still showing the account
// from before would show one account's screen and act as another, so each
// tab says who it is showing in this app's own storage, and a tab that
// sees another tab say somebody else loads again.
const SHOWN_KEY = "psibase.account-shown.v1";

/**
 * Keeps this tab the same account as every other tab of the app. Mount it
 * once, wherever the account is shown on every page (the account menu).
 */
export const useOneAccountInEveryTab = () => {
    const { data: user, isSuccess } = useCurrentUser();
    useEffect(() => {
        if (!isSuccess) return;
        const shown = user ?? "";
        try {
            if (window.localStorage.getItem(SHOWN_KEY) !== shown)
                window.localStorage.setItem(SHOWN_KEY, shown);
        } catch {
            return; // No storage: the tabs cannot tell each other.
        }
        // Fired in the other tabs of this app, never in the one that wrote.
        const changed = (event: StorageEvent) => {
            if (
                event.key === SHOWN_KEY &&
                event.newValue !== null &&
                event.newValue !== shown
            )
                window.location.reload();
        };
        window.addEventListener("storage", changed);
        return () => window.removeEventListener("storage", changed);
    }, [user, isSuccess]);
};

/**
 * The accounts the user has made available to this app on this browser:
 * those they have entered it as. The app may be switched to any of them
 * without leaving it.
 */
export const useConnectedAccounts = (enabled = true) =>
    useQuery({
        queryKey: ["connectedAccounts"] as const,
        queryFn: async (): Promise<string[]> => {
            const res = await supervisor.functionCall({
                service: "host",
                plugin: "accounts",
                intf: "activeApp",
                method: "getConnectedAccounts",
                params: [],
            });
            return Array.isArray(res)
                ? res.filter((a): a is string => typeof a === "string")
                : [];
        },
        enabled,
        staleTime: 30000,
    });

/**
 * Switches this app to another of the accounts made available to it. The
 * page loads again as that account, and so does every other tab of the
 * app (useOneAccountInEveryTab).
 */
export const useSwitchAccount = () =>
    useMutation({
        mutationFn: async (account: string) => {
            await supervisor.functionCall({
                service: "host",
                plugin: "accounts",
                intf: "activeApp",
                method: "login",
                params: [account],
            });
            window.location.reload();
            // The page is leaving; nothing runs after this.
            await new Promise<void>(() => {});
        },
    });
