import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import { clientPlugin } from "@psibase/common-lib";

import { switchToAccountUrl } from "../components/account-menu/links";
import { hostOnlyPage } from "../lib/host-only";
import { hostSession } from "../lib/host-session";
import { supervisor } from "../lib/supervisor";
import { fetchCurrentUser, useCurrentUser } from "./use-current-user";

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
    useHostAgrees(isSuccess ? (user ?? null) : undefined);
    useHostSessionFollowed(isSuccess ? (user ?? null) : undefined);
};

const CONNECTED_ACCOUNTS = ["connectedAccounts"] as const;

/**
 * In a page that uses only the host (../lib/host-only.ts): the page
 * follows what the host tells it about who is signed in. A legacy page is
 * told nothing here and does nothing.
 *
 *  - The host the page is attached to runs as somebody else than the page
 *    shows, or its session is another (an account was switched to, signed
 *    in or logged out in any tab; `onState`, `onSession`). The page asks
 *    who is signed in now, and if that is not the account it shows, it
 *    loads again: it would otherwise show one account's screen attached to
 *    another's host. This does not wait for another tab to say so in this
 *    app's storage (above), which a tab that never came back to the app
 *    does not do. (`onSession` is told of every such change from the
 *    moment this listens. `onState` is told the state as it is at that
 *    moment too, so a change that came between this page learning who is
 *    signed in and this hook listening is not missed.)
 *  - The accounts connected to this app changed while the user did not
 *    (`onSessionChanged`), or the session is another for the same user:
 *    the list of accounts to switch to is asked for again.
 *
 * `shown` is the account on the page, `null` for nobody, `undefined` while
 * that is not known yet.
 */
const useHostSessionFollowed = (shown: string | null | undefined) => {
    const client = useQueryClient();
    useEffect(() => {
        if (shown === undefined || !hostOnlyPage()) return;
        let stopped = false;
        const again = () =>
            void client.invalidateQueries({ queryKey: CONNECTED_ACCOUNTS });
        const follow = async () => {
            const now = await currentUserNow();
            if (stopped || now === undefined) return;
            if (now !== shown) window.location.reload();
        };
        const plugin = clientPlugin();
        const stops = [
            plugin.onState((state) => {
                if ((state.user || null) !== shown) void follow();
            }),
            plugin.onSession(() => {
                void follow();
                again();
            }),
            plugin.onSessionChanged(again),
        ];
        return () => {
            stopped = true;
            stops.forEach((stop) => stop());
        };
    }, [shown, client]);
};

/**
 * The account the node takes this app's host for
 * (gofractally/psibase#2328): the one its session cookie names, which the
 * page cannot read. `null` is nobody. `undefined`: the node could not be
 * asked, or does not answer this (an older node serves the app's own page
 * here), and nothing is concluded from that.
 */
export const hostAccount = async (): Promise<string | null | undefined> => {
    try {
        const reply = await fetch("/common/whoami", { cache: "no-store" });
        if (!reply.ok) return undefined;
        const body: unknown = await reply.json();
        if (typeof body !== "object" || body === null) return undefined;
        const account = (body as { account?: unknown }).account;
        if (typeof account === "string") return account;
        return account === null ? null : undefined;
    } catch {
        return undefined;
    }
};

// When this app last sent the visitor to the sign-in app to be entered
// again, and as whom: `{account, at}`. Kept so that a browser that will
// not keep the host's cookie is sent once and not round and round.
const REENTERED_KEY = "psibase.account-reentered.v1";
const REENTER_AGAIN_MS = 10 * 60 * 1000;
const ASK_AGAIN_MS = 30 * 1000;
const SETTLE_MS = 1500;

/**
 * Notes that the visitor is being sent to be entered as `account` again.
 * False when they were sent for it a short while ago, or when there is no
 * storage to remember it in: then they are not sent.
 */
const mayReenter = (account: string): boolean => {
    try {
        const kept = window.localStorage.getItem(REENTERED_KEY);
        let last: { account?: unknown; at?: unknown } | null = null;
        try {
            last = kept ? JSON.parse(kept) : null;
        } catch {
            // Not what this wrote: as if nothing were kept.
        }
        if (
            last?.account === account &&
            typeof last.at === "number" &&
            Math.abs(Date.now() - last.at) < REENTER_AGAIN_MS
        )
            return false;
        window.localStorage.setItem(
            REENTERED_KEY,
            JSON.stringify({ account, at: Date.now() }),
        );
        return true;
    } catch {
        return false;
    }
};

/** Who is signed in now, not what this page was told a while ago. */
const currentUserNow = async (): Promise<string | null | undefined> => {
    try {
        return await fetchCurrentUser();
    } catch {
        return undefined;
    }
};

/**
 * Sees to it that the account this page shows is the one the node takes
 * its requests for. The two are set together when the app is entered, and
 * come apart when the host's cookie is lost, its token is no longer good,
 * or the cookie is another account's: the page would then show an account
 * while the node answers it as nobody, or bills somebody else for what it
 * asks, and nothing on the page would say so.
 *
 *  - The supervisor names somebody else by now: this page is behind
 *    (another tab switched), and loads again.
 *  - The node says nobody, or names another account, twice, a moment
 *    apart, while the supervisor still names the account shown: the
 *    visitor is sent to the sign-in app to be entered as that account
 *    again, once in a while at most. What the supervisor holds is the
 *    user's last choice for this app, so the cookie is set to it and not
 *    the other way round. (Twice, because entering an app and signing
 *    out of it change the cookie a moment before the supervisor's
 *    record: a look in between must neither undo a switch nor sign back
 *    in.)
 *
 * `shown` is the account on the page, `null` for nobody (nothing to
 * check), `undefined` while that is not known yet.
 */
const useHostAgrees = (shown: string | null | undefined) => {
    useEffect(() => {
        if (!shown) return;
        let stopped = false;
        let asked = 0;
        const disagrees = async (): Promise<"behind" | "apart" | undefined> => {
            const host = await hostAccount();
            if (host === undefined || host === shown) return undefined;
            const now = await currentUserNow();
            if (now === undefined) return undefined;
            return now !== shown ? "behind" : "apart";
        };
        const check = async () => {
            if (stopped || Date.now() - asked < ASK_AGAIN_MS) return;
            asked = Date.now();
            let found = await disagrees();
            if (found === "apart") {
                await new Promise((done) => setTimeout(done, SETTLE_MS));
                found = await disagrees();
            }
            if (stopped || !found) return;
            if (found === "behind") return window.location.reload();
            if (mayReenter(shown))
                window.location.assign(switchToAccountUrl(shown));
        };
        const seen = () => {
            if (document.visibilityState === "visible") void check();
        };
        seen();
        document.addEventListener("visibilitychange", seen);
        return () => {
            stopped = true;
            document.removeEventListener("visibilitychange", seen);
        };
    }, [shown]);
};

/**
 * The accounts the user has made available to this app on this browser:
 * those they have entered it as. The app may be switched to any of them
 * without leaving it.
 */
export const useConnectedAccounts = (enabled = true) =>
    useQuery({
        queryKey: CONNECTED_ACCOUNTS,
        queryFn: async (): Promise<string[]> => {
            // From the host in a page that uses only the host; from the
            // legacy supervisor otherwise (../lib/host-session.ts).
            const session = await hostSession();
            if (session) return session.accounts;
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
