import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
    createContext,
    useCallback,
    useContext,
    useEffect,
    useRef,
    useState,
    useSyncExternalStore,
} from "react";

import {
    AccountChangedError,
    account,
    dock,
    raiseReadFloor,
} from "@psibase/common-lib";

import { type Live, type LiveState, oldestRead, startLive } from "@/lib/live";
import { escrow } from "@/lib/plugin";
import { READ, TICKET_READ } from "@/lib/reads";
import {
    LIVE_QUERY,
    getAgents,
    getOpened,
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

/** The account the page was drawn for. */
export type Shown = { user: string };
export const ShownContext = createContext<Shown | null>(null);

export const useShown = (): Shown => {
    const shown = useContext(ShownContext);
    if (!shown) throw new Error("outside the layout");
    return shown;
};

/**
 * WHETHER THE PAGE IS KEPT CURRENT BY THE ESCROW'S OWN UI EVENTS, and the
 * person's moment (`check`): lib/live.ts, which says all of it, given the
 * supervisor's stream, the page's read floor, the dock's word that the
 * page is in front, and react-query's cache as what the page read. NO
 * TIMER: not live, the page reads again when the person acts and never
 * because time passed.
 */
export function useLive(user: string): { state: LiveState; check: () => void } {
    const client = useQueryClient();
    const [state, setState] = useState<LiveState>("connecting");
    const live = useRef<Live | null>(null);

    useEffect(() => {
        const started = startLive({
            subscribe: (onMessage) =>
                supervisor.queryOwnService(LIVE_QUERY, onMessage),
            floor: raiseReadFloor,
            read: () => void client.invalidateQueries({ queryKey: [KEY] }),
            onState: setState,
            // (Shown again: the dock's word, never the document's own.)
            onShown: (handler) =>
                dock.onVisibility((visible) => visible && handler()),
        });
        live.current = started;
        return () => {
            started.stop();
            live.current = null;
            // Nothing of this account is kept once its pages are gone
            // (what was read is dropped here, by no clock: lib/reads.ts).
            client.removeQueries({ queryKey: [KEY, user] });
        };
    }, [user, client]);

    const check = useCallback(() => live.current?.check(), []);
    return { state, check };
}

/**
 * The time of the oldest read the page shows now, for "as of"; null
 * where nothing shown has been read yet.
 */
export function useReadAt(user: string): number | null {
    const cache = useQueryClient().getQueryCache();
    return useSyncExternalStore(
        useCallback((changed: () => void) => cache.subscribe(changed), [cache]),
        () =>
            oldestRead(
                cache
                    .findAll({ queryKey: [KEY, user], type: "active" })
                    .map((query) => query.state.dataUpdatedAt),
            ),
    );
}

export const useAgents = () => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "agents"],
        queryFn: getAgents,
        ...READ,
    });
};

export const useTickets = () => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "tickets"],
        queryFn: () => getTickets(user),
        ...READ,
    });
};

export const useWaiting = () => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "waiting"],
        queryFn: () => getWaiting(user),
        ...READ,
    });
};

/**
 * (An answer that was refused is shown as it is, with a press that reads
 * again: the token service refuses a ticket's history while its index is
 * built.)
 */
export const useTicket = (id: string) => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "ticket", id],
        queryFn: () => getTicket(id),
        ...TICKET_READ,
    });
};

/**
 * The open tickets the account created under `seed`: how the page finds
 * the ticket it just opened, whose number the escrow made. Read once the
 * plugin has answered the seed, and again (as every read here) at each
 * event of the escrow, at the event's block or after: so the answer that
 * has the ticket comes with the opening's own event, and nothing is asked
 * a number of times with a pause between.
 */
export const useOpened = (seed: number | null) => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "opened", seed],
        queryFn: () => getOpened(user, seed!),
        enabled: seed !== null,
        ...READ,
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
        ...READ,
    });
};

export const useToken = (id: number | null) => {
    const { user } = useShown();
    return useQuery({
        queryKey: [KEY, user, "token", id],
        queryFn: () => getToken(id!),
        enabled: id !== null,
        ...READ,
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
