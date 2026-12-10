// The page library, as much of it as this page uses.
//
// The library itself is not part of this project: every psibase network
// serves it at /common/common-lib.js, and the page imports it from there
// when it runs. TypeScript only needs to know the shape of what is used,
// which is declared here; tsconfig.json ("paths") says that this file
// describes that address. (Inside the psibase repository the full types
// are the package @psibase/common-lib.)
/** Whether what the plugin answers is current, and who is signed in. */
export interface ClientPluginState {
    status: "starting" | "live" | "stale" | "not live";
    reason: string;
    /** The account signed in at this app; "" for nobody. */
    user: string;
    /** This page's app: the account it is served from. */
    service: string;
    session: number;
}

/** Why a call gave no result. `message` is for the person. */
export class ClientPluginError extends Error {
    readonly source: "plugin" | "host";
    readonly code?: string;
}

type MethodMap = Record<string, { args: object; result: unknown }>;
type EventMap = Record<string, object>;

export interface ClientPlugin<M extends MethodMap, E extends EventMap> {
    /** One request of the plugin; its result, or a ClientPluginError thrown. */
    call<K extends keyof M & string>(method: K, args: M[K]["args"]): Promise<M[K]["result"]>;
    /** Told each time the plugin emits `event`. Returns the function that stops it. */
    on<K extends keyof E & string>(event: K, handler: (args: E[K]) => void): () => void;
    state(): ClientPluginState;
    /** Called at once with the state as it is, then at each change. */
    onState(handler: (state: ClientPluginState) => void): () => void;
    /** Told when another account signed in or the plugin was started again. */
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** This page's own app's client plugin. Nothing names a service. */
export function clientPlugin<M extends MethodMap, E extends EventMap>(): ClientPlugin<M, E>;

/** Signing in and out. These are visits to the network's own pages, never something a page does itself. */
export const account: {
    readonly current: string | null;
    readonly ready: Promise<string | null | undefined>;
    on(event: "change", handler: (account: string | null) => void): void;
    signIn(): Promise<void>;
    signOut(): Promise<void>;
};
