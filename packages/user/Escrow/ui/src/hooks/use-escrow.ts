import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useEffect, useState } from "react";

import { AccountChangedError, account } from "@psibase/common-lib";

import { escrow } from "@/lib/plugin";
import {
    LIVE_QUERY,
    getAgents,
    getHeadBlock,
    getTicket,
    getTickets,
    getToken,
    getWaiting,
} from "@/lib/queries";

import {
    type PluginCall,
    callPluginFunction,
} from "@shared/lib/plugins/lib/call-plugin-function";
import { supervisor } from "@shared/lib/supervisor";
import { toast } from "@shared/shadcn/ui/sonner";

/** Every key of what this page read from the escrow. */
const KEY = "escrow";

/**
 * The account the page was drawn for, and whether the node is sending
 * the escrow's events to it (`live`).
 */
export type Shown = { user: string; live: boolean };
export const ShownContext = createContext<Shown | null>(null);

export const useShown = (): Shown => {
    const shown = useContext(ShownContext);
    if (!shown) throw new Error("outside the layout");
    return shown;
};

/**
 * THE PAGE IS KEPT CURRENT BY THE ESCROW'S OWN UI EVENTS. The supervisor
 * runs a small query against this page's own service on the node's event
 * socket (`queryOwnService`) and then passes on the escrow's events that
 * name this account as a reader (`stepped`, `changed`) and the public one
 * (`agentSet`). Each tells the page that something it shows changed: what
 * it read is read again. (The events are not decoded here: `changed`
 * carries only a ticket's id, and a ticket's amounts are the token
 * service's rows, which the page reads through the query in any case.)
 *
 * Returns whether the stream is up. While it is not (the node sends
 * events to as many sockets as it allows, or the socket failed), the
 * page's queries are asked again every 10 seconds instead: THE FALLBACK,
 * and the only polling this page does.
 */
export function useLive(user: string | null | undefined): boolean {
    const client = useQueryClient();
    const [live, setLive] = useState(false);

    useEffect(() => {
        if (!user) return;
        let disposed = false;
        let stop: (() => void) | undefined;
        let timer: ReturnType<typeof setTimeout> | undefined;
        let attempt = 0;

        // AN EVENT COMES BEFORE ITS BLOCK IS DONE (the node sends a
        // block's events a transaction at a time, while the block is
        // being built), and a query reads finished blocks: asked at once,
        // it would answer what was there before the step. So what the
        // page read is read again when the node's head has reached the
        // event's block (asked for, a few times a second, for at most 6
        // seconds; then read again in any case).
        let wanted = 0;
        let settling = false;
        const settle = async (block: number) => {
            wanted = Math.max(wanted, block);
            if (settling) return;
            settling = true;
            try {
                for (let i = 0; i < 20 && !disposed; i++) {
                    const head = await getHeadBlock().catch(() => 0);
                    if (head >= wanted) break;
                    await new Promise((resolve) => setTimeout(resolve, 300));
                }
            } finally {
                settling = false;
            }
            if (!disposed) void client.invalidateQueries({ queryKey: [KEY] });
        };
        const again = (ms: number) => {
            stop?.();
            stop = undefined;
            if (disposed) return;
            setLive(false);
            timer = setTimeout(connect, ms);
        };
        const connect = () => {
            if (disposed) return;
            stop = supervisor.queryOwnService(LIVE_QUERY, (message) => {
                if (disposed) return;
                switch (message.kind) {
                    case "result":
                        if (message.status !== 200) return again(5000);
                        attempt = 0;
                        setLive(true);
                        // What happened before the stream began.
                        void client.invalidateQueries({ queryKey: [KEY] });
                        return;
                    case "events":
                        void settle(message.block);
                        return;
                    case "reset":
                    case "gap":
                        return again(0);
                    case "closed":
                        // Full: asked again much later, as the node asks.
                        return again(
                            message.full
                                ? 30_000 + Math.random() * 30_000
                                : Math.min(10_000, 1000 * 2 ** attempt++),
                        );
                }
            });
        };
        connect();
        return () => {
            disposed = true;
            clearTimeout(timer);
            stop?.();
            setLive(false);
        };
    }, [user, client]);

    return live;
}

/** While the stream is down: every 10 seconds. */
const fallback = (live: boolean) => (live ? false : 10_000);

export const useAgents = () => {
    const { user, live } = useShown();
    return useQuery({
        queryKey: [KEY, user, "agents"],
        queryFn: getAgents,
        refetchInterval: fallback(live),
    });
};

export const useTickets = () => {
    const { user, live } = useShown();
    return useQuery({
        queryKey: [KEY, user, "tickets"],
        queryFn: () => getTickets(user),
        refetchInterval: fallback(live),
    });
};

export const useWaiting = () => {
    const { user, live } = useShown();
    return useQuery({
        queryKey: [KEY, user, "waiting"],
        queryFn: () => getWaiting(user),
        refetchInterval: fallback(live),
    });
};

export const useTicket = (id: string) => {
    const { user, live } = useShown();
    return useQuery({
        queryKey: [KEY, user, "ticket", id],
        queryFn: () => getTicket(id),
        // (An answer that was refused is asked for again: the token
        // service refuses a ticket's history while its index is built.)
        retry: false,
        refetchInterval: (query) =>
            query.state.error ? 5000 : fallback(live),
    });
};

/**
 * What the account set aside for the escrow in a token and opened no deal
 * with: its own rows, read for it by the token wallet's plugin (which asks
 * the account, the first time, whether the escrow app may use the wallet:
 * so it is read only when the account asks for it, `enabled`).
 */
export const useSetAside = (tokenId: number | null, enabled: boolean) => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "set-aside", tokenId],
        queryFn: () => callPluginFunction(escrow.deals.setAsideRows, [tokenId!]),
        enabled: enabled && tokenId !== null,
        retry: false,
    });
};

export const useToken = (id: number | null) => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "token", id],
        queryFn: () => getToken(id!),
        enabled: id !== null,
    });
};

/**
 * ONE STEP, TAKEN AS THE ACCOUNT THE PAGE SHOWS. The escrow's plugin is a
 * per-call plugin, which acts as whoever the app is entered as when it
 * runs, and the library's bound call (`account.callAs`) reaches client
 * plugins only. So the node is asked who the app is entered as right
 * before the call, and nothing is sent if that is no longer the account
 * this page was drawn for: the page says so and draws itself again.
 * (Between that answer and the call there is still a moment in which
 * another tab could switch: the bound call closes it, this cannot.)
 */
export type Act = {
    call: PluginCall<never[], unknown>;
    params: unknown[];
    /** What the notices say: while it runs, when done, when refused. */
    doing: string;
    done: string;
    failed: string;
};

/** A typed plugin call with its arguments, as `useAct` takes it. */
export const act = <P extends unknown[], R>(
    call: PluginCall<P, R>,
    params: P,
    words: { doing: string; done: string; failed: string },
): Act => ({
    call: call as unknown as PluginCall<never[], unknown>,
    params,
    ...words,
});

export function useAct(onDone?: (result: unknown, act: Act) => void) {
    const { user } = useShown();
    const client = useQueryClient();
    return useMutation<unknown, Error, Act, string | number>({
        mutationKey: [KEY, "act"],
        mutationFn: async ({ call, params }: Act) => {
            const now = await account.refresh();
            if (now !== undefined && now !== user)
                throw new AccountChangedError(user, now);
            return callPluginFunction(
                call as unknown as PluginCall<unknown[], unknown>,
                params,
            );
        },
        onMutate: (act) => toast.loading(act.doing),
        onError: (error, act, id) => {
            toast.error(act.failed, { description: error.message, id });
            if (error instanceof AccountChangedError) void client.resetQueries();
        },
        onSuccess: (result, act, id) => {
            toast.success(act.done, { id });
            void client.invalidateQueries({ queryKey: [KEY] });
            onDone?.(result, act);
        },
    });
}
