import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import { activityChanged } from "@/lib/history-merge";
import { LiveSession, retryDelayMs } from "@/lib/live-socket";
import { type Wallet, zLiveView } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";
import SharedQueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";

import { refreshHistoryHead } from "./use-history";

export type LiveStatus = "connecting" | "live" | "reconnecting";

export type LiveWallet = {
    /** The last wallet the view held; `null` until the first one. */
    wallet: Wallet | null;
    status: LiveStatus;
};

/**
 * The signed-in user's wallet, kept current without asking again.
 *
 * It asks the supervisor for this service's events
 * (`subscribeOwnEvents`: the supervisor holds the socket to the node and
 * signs it in as the user; this page opens none), asks the plugin once for
 * the wallet (`live.start`) and from then on hands the plugin each later
 * block's events (`live.apply`). Nothing is polled and nothing is refetched
 * after a write. On a reset, on `restart`, and whenever the subscription
 * closes, it starts again from the beginning, after 1s, 2s, 5s and then
 * every 10s.
 *
 * The subscription is the user's as of when it was made. The supervisor
 * closes it when it sees another user or none, and this hook makes a new
 * one whenever `user` changes: both are needed (see `subscribeOwnEvents`).
 *
 * Use it once (the layout does) and read the result from `useWallet`.
 */
export function useLiveWallet(user: string | null | undefined): LiveWallet {
    const queryClient = useQueryClient();
    const [live, setLive] = useState<{
        user: string;
        wallet: Wallet | null;
        status: LiveStatus;
    } | null>(null);
    const shown = useRef<Wallet | null>(null);

    useEffect(() => {
        if (!user) return;
        shown.current = null;

        let disposed = false;
        let attempt = 0;
        let timer: ReturnType<typeof setTimeout> | undefined;
        let endCurrent: (() => void) | undefined;

        const setStatus = (status: LiveStatus) =>
            setLive((old) => ({
                user,
                wallet: old?.user === user ? old.wallet : null,
                status,
            }));

        const show = (wallet: Wallet) => {
            const before = shown.current;
            shown.current = wallet;
            setLive({ user, wallet, status: "live" });
            // New history is read when, and only when, the events of a
            // later block moved something history records.
            if (
                before &&
                wallet.block !== before.block &&
                activityChanged(before, wallet)
            ) {
                void refreshHistoryHead(queryClient, user);
            }
        };

        /** A plugin answer, refused unless it is this user's wallet. */
        const check = (answer: unknown) => {
            const view = zLiveView.parse(answer);
            if (view.wallet.user !== user) {
                // Signed in as somebody else since the page asked who.
                void queryClient.invalidateQueries({
                    queryKey: SharedQueryKey.currentUser(),
                });
                throw new Error("wallet of another account");
            }
            return view;
        };

        const connect = () => {
            let ended = false;

            const session = new LiveSession<Wallet>({
                start: async () =>
                    check(await callPluginFunction(tokens2.live.start, [[]])),
                apply: async (state, block, bodies) =>
                    check(
                        await callPluginFunction(tokens2.live.apply, [
                            state,
                            block,
                            bodies,
                        ]),
                    ),
                onWallet: (wallet) => {
                    if (ended || disposed) return;
                    attempt = 0;
                    show(wallet);
                },
                onFail: () => fail(),
            });

            // Never called before this function has returned.
            const unsubscribe = supervisor.subscribeOwnEvents((events) => {
                if (ended) return;
                if (events.kind === "closed") fail();
                else if (events.kind === "events")
                    session.receive({
                        type: "events",
                        block: events.block,
                        bodies: events.bodies,
                    });
                else session.receive({ type: events.kind, block: events.block });
            });

            const end = () => {
                ended = true;
                session.stop();
                unsubscribe();
            };
            const fail = () => {
                if (ended || disposed) return;
                end();
                setStatus("reconnecting");
                timer = setTimeout(connect, retryDelayMs(attempt++));
            };
            endCurrent = end;
        };

        setStatus("connecting");
        connect();

        return () => {
            disposed = true;
            clearTimeout(timer);
            endCurrent?.();
        };
    }, [user, queryClient]);

    if (!user || live?.user !== user) {
        return { wallet: null, status: "connecting" };
    }
    return { wallet: live.wallet, status: live.status };
}
