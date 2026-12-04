// The health page's two sources, for React (gofractally/psibase#2396): the
// live stream (src/health/stream.ts) and a range asked of the node. Both are
// requests to the admin host itself, so the session's cookie is their
// authority and nothing is added to them (src/lib/admin-requests.ts).
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";

import { adminFetch, adminWebSocket } from "../lib/admin-fetch";
import { type HealthRecord, decodeRange, rangePath } from "./record";
import { type HealthInfo, INFO_ROUTE, assumedInfo, infoOf } from "./info";
import { RECORDER_ROUTE, type Setting, settingOf } from "./recorder";
import { type SocketLike, type StreamState, healthStream } from "./stream";

const RECORDER = RECORDER_ROUTE;
/**
 * What the node says of its record and its store (src/health/info.ts), asked
 * each time the page opens and never kept from one opening to the next.
 */
export const useHealthInfo = (on: boolean) =>
    useQuery({
        queryKey: ["health", "info"],
        enabled: on,
        staleTime: 0,
        gcTime: 0,
        refetchOnMount: "always",
        refetchOnWindowFocus: false,
        retry: false,
        queryFn: async (): Promise<HealthInfo> => {
            const reply = await adminFetch(INFO_ROUTE, { headers: { Accept: "application/json" } });
            if (reply.status === 404) return assumedInfo("this node does not say its store's sizes");
            if (reply.status === 503) return assumedInfo("this node had no store open when it started, and does not know its sizes");
            if (!reply.ok) throw new Error((await reply.text()) || `The node answered ${reply.status}.`);
            return infoOf(await reply.json());
        },
    });

/** The recorder's setting; `absent`: the node has no such route, it does not record health. */
export type Recorder = { absent: true } | ({ absent: false; sample: boolean } & Setting);

/**
 * A stand-in for a node (e2e/health-standin.mjs) says that it is one with
 * this header on its answers. No node sends it. The page then says "Sample
 * data", so that made-up figures are never taken for a node's.
 */
const STAND_IN = "X-Psibase-Stand-In";

const said = async (reply: Response): Promise<Recorder> => {
    if (reply.status === 404) return { absent: true };
    if (!reply.ok) throw new Error((await reply.text()) || `The node answered ${reply.status}.`);
    return { absent: false, ...settingOf(await reply.json()), sample: reply.headers.get(STAND_IN) === "1" };
};

export const useRecorder = () =>
    useQuery({
        queryKey: ["health", "recorder"],
        queryFn: async () => said(await adminFetch(RECORDER, { headers: { Accept: "application/json" } })),
        retry: false,
        refetchInterval: (query) => (query.state.data?.absent ? false : 30000),
    });

export const useSetRecorder = () => {
    const client = useQueryClient();
    return useMutation({
        mutationFn: async (enabled: boolean) =>
            said(
                await adminFetch(RECORDER, {
                    method: "PUT",
                    headers: { "Content-Type": "application/json", Accept: "application/json" },
                    body: JSON.stringify({ enabled }),
                }),
            ),
        // Off removed the ring and on made a new one: what the node says of its record is read again.
        onSuccess: (now) => {
            client.setQueryData(["health", "recorder"], now);
            return client.invalidateQueries({ queryKey: ["health", "info"] });
        },
    });
};

/**
 * Reads the node's word on its record and the setting again. For a change
 * the page did not make: the node says `recorder off` on the stream, and the
 * first record after any change has the flag of an interruption.
 */
export const useReread = () => {
    const client = useQueryClient();
    return useCallback(() => {
        void client.invalidateQueries({ queryKey: ["health", "info"] });
        void client.invalidateQueries({ queryKey: ["health", "recorder"] });
    }, [client]);
};

/** The live stream, open while `on`. */
export const useHealthStream = (on: boolean): StreamState => {
    const stream = useMemo(() => {
        const listeners = new Set<() => void>();
        const made = healthStream({
            open: () => adminWebSocket("/native/admin/health/stream") as unknown as SocketLike,
            onChange: () => listeners.forEach((tell) => tell()),
        });
        return {
            ...made,
            subscribe: (tell: () => void) => {
                listeners.add(tell);
                return () => {
                    listeners.delete(tell);
                };
            },
        };
    }, []);
    useEffect(() => {
        if (!on) return;
        stream.start();
        return () => stream.stop();
    }, [on, stream]);
    return useSyncExternalStore(stream.subscribe, stream.state);
};

/**
 * The last `span` seconds up to `end`, in at most `points` intervals. Asked
 * again as time passes; meanwhile the last answer stays.
 */
export const useHealthRange = (span: number | undefined, end: () => number, points = 300) =>
    useQuery({
        queryKey: ["health", "range", span, points],
        enabled: span !== undefined,
        placeholderData: keepPreviousData,
        refetchInterval: span === undefined ? false : Math.max(10000, (span / points) * 1000),
        queryFn: async () => {
            const to = end();
            const reply = await adminFetch(rangePath(to - span!, to, points));
            if (!reply.ok) throw new Error((await reply.text()) || `The node answered ${reply.status}.`);
            return { ...decodeRange(new Uint8Array(await reply.arrayBuffer())), from: to - span!, to };
        },
    });

/**
 * The node's latest health record, for a page that shows a few of its
 * figures and does not hold the stream (the dashboard): the last ten
 * seconds as one interval, whose "maximum" record has each gauge's latest
 * or greatest value. Nothing from a node that does not record health (404)
 * or has no record of those seconds.
 */
export const useLatestHealth = () =>
    useQuery({
        queryKey: ["health", "latest"],
        refetchInterval: 10000,
        retry: false,
        queryFn: async (): Promise<{ absent: true } | { absent: false; record: HealthRecord | undefined; sample: boolean }> => {
            const to = Math.floor(Date.now() / 1000) + 1;
            const reply = await adminFetch(rangePath(to - 10, to, 1));
            if (reply.status === 404) return { absent: true };
            if (!reply.ok) throw new Error((await reply.text()) || `The node answered ${reply.status}.`);
            const range = decodeRange(new Uint8Array(await reply.arrayBuffer()));
            return { absent: false, record: range.buckets[0]?.max, sample: reply.headers.get(STAND_IN) === "1" };
        },
    });
