import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";

import { switchToAccountUrl } from "../components/account-menu/links";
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
 * Switches this app to another of the accounts made available to it, by
 * way of the sign-in app (see `switchToAccountUrl`). The page comes back
 * as that account, and every other tab of the app follows
 * (useOneAccountInEveryTab).
 */
export const switchAccount = (account: string) => {
    // A switch needs a click (the owner's rule, 2026-11-30: "a switch
    // requires a click... still gameable, but better than nothing"). This
    // is the gameable kind: the page's own library refuses to switch
    // unless the browser says the user has just acted on this page. An
    // app that wants to cheat can go to the sign-in app's address itself;
    // nothing on that side can tell a click from a script, since the
    // sign-in app is reached by a navigation. A browser that does not
    // report activation is taken at its word.
    const activation = (
        navigator as Navigator & { userActivation?: { isActive: boolean } }
    ).userActivation;
    if (activation && !activation.isActive) {
        throw new Error("An account is switched by its user, with a click.");
    }
    window.location.assign(switchToAccountUrl(account));
};
