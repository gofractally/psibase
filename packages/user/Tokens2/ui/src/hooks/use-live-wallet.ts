import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import { activityChanged } from "@/lib/history-merge";
import {
    LIVE_AFTER_MS,
    type LiveMessage,
    LiveSession,
    fullRetryDelayMs,
    retryDelayMs,
} from "@/lib/live-socket";
import { type Wallet, zLiveView } from "@/lib/schemas";
import { noteWalletTokens } from "@/lib/wallet";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";
import SharedQueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";

import { refreshHistoryHead } from "./use-history";

/** The tokens watched whether or not the user holds them: none. */
const WATCH: number[] = [];

/**
 * `not-live`: the node answered the wallet query and sends no events,
 * because it sends them to as many as it allows. The wallet shown is as of
 * that answer; it is asked for again from time to time.
 */
export type LiveStatus = "connecting" | "live" | "reconnecting" | "not-live";

export type LiveWallet = {
    /** The last wallet the view held; `null` until the first one. */
    wallet: Wallet | null;
    status: LiveStatus;
};

/**
 * The signed-in user's wallet, kept current without asking again.
 *
 * It asks the plugin for the text of the wallet query (`live.query`) and
 * hands that to the supervisor (`queryOwnService`: the supervisor holds the
 * socket to the node and signs it in as the user; this page opens none).
 * The node answers the query on the socket and then sends this service's
 * events from the block after the answer, so the two are one stream with
 * nothing between them. The answer and its block go to the plugin
 * (`live.open`), and each block of events after it to `live.apply`.
 * Nothing is polled and nothing is refetched after a write. On a reset, on
 * a gap, on `restart`, and whenever the socket closes, it starts again
 * from the beginning, after 1s, 2s, 5s and then every 10s.
 *
 * A node that sends events to as many sockets as it allows still answers
 * the query and then closes the socket, saying so (`closed` with `full`).
 * The wallet it answered is shown, the status is `not-live`, and the query
 * is asked again 30 to 60 seconds later, for as long as that goes on; it
 * is `live` again once events arrive or the socket has stayed open longer
 * than such a node leaves it.
 *
 * The socket is the user's as of when it was opened. The supervisor closes
 * it when it sees another user or none, and this hook asks again whenever
 * `user` changes: both are needed (see `queryOwnService`).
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
        let askedAgain = false;
        // The node had no place for the socket the last time, and has
        // not been seen to send this one events since.
        let notLive = false;
        let timer: ReturnType<typeof setTimeout> | undefined;
        let liveTimer: ReturnType<typeof setTimeout> | undefined;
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
            setLive({ user, wallet, status: notLive ? "not-live" : "live" });
            // New history is read when, and only when, events moved
            // something history records. Not "the events of a later
            // block": a block's events come a transaction at a time, so
            // the wallet can change twice within one block.
            if (before && activityChanged(before, wallet)) {
                void refreshHistoryHead(queryClient, user, wallet.block);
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
            // Before anything is drawn from it: tokens are named by the
            // symbols these details carry.
            noteWalletTokens(view.wallet.tokens);
            return view;
        };

        // A wallet that cannot be shown is tried again, and the reason
        // is in the console for whoever looks: the page itself only says
        // that it is trying.
        const explained = async <T,>(what: string, call: () => Promise<T>) => {
            try {
                return await call();
            } catch (error) {
                console.warn(`The wallet could not be ${what}:`, error);
                throw error;
            }
        };

        const connect = () => {
            let ended = false;
            let stop: (() => void) | undefined;

            const session = new LiveSession<Wallet>({
                open: (answer, block) =>
                    explained("opened from the node's answer", async () =>
                        check(
                            await callPluginFunction(tokens2.live.open, [
                                answer,
                                block,
                                WATCH,
                            ]),
                        ),
                    ),
                apply: (state, block, bodies) =>
                    explained(`brought up to block ${block}`, async () =>
                        check(
                            await callPluginFunction(tokens2.live.apply, [
                                state,
                                block,
                                bodies,
                            ]),
                        ),
                    ),
                onWallet: (wallet) => {
                    if (ended || disposed) return;
                    attempt = 0;
                    askedAgain = false;
                    show(wallet);
                },
                onFail: () => fail(),
                // The node took back what it had sent. Nothing is wrong
                // with the connection, so the wallet is asked for again at
                // once and the page goes on saying it is live, showing
                // what it has. Once: a second reset before a wallet came
                // of the first is treated as a failure, with its wait.
                onReset: () => {
                    if (ended || disposed) return;
                    if (askedAgain) return fail();
                    askedAgain = true;
                    end();
                    connect();
                },
            });

            const end = () => {
                ended = true;
                clearTimeout(liveTimer);
                session.stop();
                stop?.();
            };
            const fail = () => {
                if (ended || disposed) return;
                end();
                setStatus("reconnecting");
                timer = setTimeout(connect, retryDelayMs(attempt++));
            };
            // The node closed the socket for having no place for it,
            // after answering if it could. Its answer may still be with
            // the plugin: that is shown first. Nothing failed, so this is
            // not counted as an attempt; the node is asked again much
            // later than after a failure, since at once it would do the
            // same.
            const full = () => {
                if (ended || disposed) return;
                clearTimeout(liveTimer);
                notLive = true;
                void session.settled().then(() => {
                    if (ended || disposed) return;
                    end();
                    setStatus("not-live");
                    timer = setTimeout(connect, fullRetryDelayMs());
                });
            };
            // This socket is being sent events, or has been left open
            // longer than a node with no place for it leaves one.
            const isLive = () => {
                clearTimeout(liveTimer);
                if (ended || disposed || !notLive) return;
                notLive = false;
                if (shown.current) setStatus("live");
            };
            endCurrent = end;

            // The query's text names the user, so it is asked for anew
            // each time; the supervisor runs it and keeps the page told.
            callPluginFunction(tokens2.live.query, [WATCH]).then((query) => {
                if (ended) return;
                stop = supervisor.queryOwnService(query, (message) => {
                    if (ended) return;
                    if (message.kind === "closed")
                        return message.full ? full() : fail();
                    if (notLive) {
                        if (message.kind === "events") isLive();
                        else if (message.kind === "result")
                            liveTimer = setTimeout(isLive, LIVE_AFTER_MS);
                    }
                    const { kind, ...rest } = message;
                    session.receive({ type: kind, ...rest } as LiveMessage);
                });
            }, fail);
        };

        setStatus("connecting");
        connect();

        return () => {
            disposed = true;
            clearTimeout(timer);
            clearTimeout(liveTimer);
            endCurrent?.();
        };
    }, [user, queryClient]);

    if (!user || live?.user !== user) {
        return { wallet: null, status: "connecting" };
    }
    return { wallet: live.wallet, status: live.status };
}
