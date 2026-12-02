// A page asks the supervisor to fetch ahead what some apps are made of, for
// someone who is likely to open them next (Supervisor/ui/src/warm.ts).
//
// The supervisor decides whether anything is done at all: only for someone
// signed in to an account, only when the network's home page asks, when
// the browser is idle and the connection is not a metered or slow one. A
// page that asks loses nothing if it is not.

export const WARM_REQUEST = "WARM_REQUEST" as const;

export interface WarmRequest {
    type: typeof WARM_REQUEST;
    id: string;
    payload: {
        /** The apps, by the name of their host: "tokens2". */
        apps: string[];
    };
}

/** What was done for one app. */
export interface WarmReport {
    app: string;
    /** Files fetched into the browser's cache, and their listed size in bytes. */
    files: number;
    bytes: number;
    /** Plugins fetched and prepared. */
    plugins: number;
    /** Why nothing, or not everything, was done. */
    skipped?: string;
}

export const isWarmRequest = (data: any): data is WarmRequest =>
    data && data.type == WARM_REQUEST;

export const buildWarmRequest = (apps: string[]): WarmRequest => ({
    type: WARM_REQUEST,
    id: window.crypto.randomUUID?.() ?? Math.random().toString(),
    payload: { apps },
});
