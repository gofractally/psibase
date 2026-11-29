import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import { activityChanged } from "@/lib/history-merge";
import {
    LiveSession,
    liveSocketUrl,
    parseLiveMessage,
    retryDelayMs,
} from "@/lib/live-socket";
import { type Wallet, zLiveView } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";
import SharedQueryKey from "@shared/lib/query-keys";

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
 * It opens a socket to the node's `x-events` site, sends the plugin's
 * subscription, asks the plugin once for the wallet (`live.start`) and
 * from then on hands the plugin each later block's events (`live.apply`).
 * Nothing is polled and nothing is refetched after a write. On a reset, on
 * `restart`, and whenever the socket closes, it starts again from the
 * beginning, after 1s, 2s, 5s and then every 10s.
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

        const connect = async () => {
            let ended = false;
            let socket: WebSocket | undefined;

            const end = () => {
                ended = true;
                session.stop();
                socket?.close();
            };
            const fail = () => {
                if (ended || disposed) return;
                end();
                setStatus("reconnecting");
                timer = setTimeout(connect, retryDelayMs(attempt++));
            };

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
                onFail: fail,
            });
            endCurrent = end;

            let subscription: string;
            try {
                subscription = await callPluginFunction(
                    tokens2.live.subscription,
                    [],
                );
            } catch {
                fail();
                return;
            }
            if (ended || disposed) return;

            try {
                socket = new WebSocket(liveSocketUrl(window.location));
            } catch {
                fail();
                return;
            }
            socket.binaryType = "arraybuffer";
            socket.onopen = () => socket?.send(subscription);
            socket.onmessage = (event) => {
                if (ended) return;
                if (!(event.data instanceof ArrayBuffer)) return;
                try {
                    session.receive(parseLiveMessage(event.data));
                } catch {
                    fail();
                }
            };
            socket.onclose = fail;
            socket.onerror = fail;
        };

        setStatus("connecting");
        void connect();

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
