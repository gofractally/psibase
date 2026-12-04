// The health page's two sources, for React (gofractally/psibase#2396): the
// live stream (src/health/stream.ts) and a range asked of the node. Both are
// requests to the admin host itself, so the session's cookie is their
// authority and nothing is added to them (src/lib/admin-requests.ts).
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useSyncExternalStore } from "react";

import { websocketURL } from "../helpers";
import { adminFetch } from "../lib/admin-fetch";
import { decodeRange, rangePath } from "./record";
import { type SocketLike, type StreamState, healthStream } from "./stream";

const RECORDER = "/native/admin/health/recorder";

/** The recorder's setting; `absent`: the node has no such route, it does not record health. */
export type Recorder = { absent: true } | { absent: false; enabled: boolean; sample: boolean };

/**
 * A stand-in for a node (e2e/health-standin.mjs) says that it is one with
 * this header on its answers. No node sends it. The page then says "Sample
 * data", so that made-up figures are never taken for a node's.
 */
const STAND_IN = "X-Psibase-Stand-In";

const said = async (reply: Response): Promise<Recorder> => {
    if (reply.status === 404) return { absent: true };
    if (!reply.ok) throw new Error((await reply.text()) || `The node answered ${reply.status}.`);
    const body = (await reply.json()) as { enabled?: unknown };
    if (typeof body.enabled !== "boolean") throw new Error("The node's answer is not the recorder's setting.");
    return { absent: false, enabled: body.enabled, sample: reply.headers.get(STAND_IN) === "1" };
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
        onSuccess: (now) => client.setQueryData(["health", "recorder"], now),
    });
};

/** The live stream, open while `on`. */
export const useHealthStream = (on: boolean): StreamState => {
    const stream = useMemo(() => {
        const listeners = new Set<() => void>();
        const made = healthStream({
            open: () => new WebSocket(websocketURL("/native/admin/health/stream")) as unknown as SocketLike,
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
