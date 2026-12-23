// The host's library is served by the node (/common/common-lib.js), as for
// every psibase page; this build does not bundle it. These are the few
// parts of it this page uses, as packages/user/CommonApi/common/packages/
// common-lib declares them.
export type ClientPluginState = { status: string; user?: string | null };
export type MethodMap = Record<string, { args: object; result: unknown }>;
export interface ClientPlugin<M extends MethodMap, E> {
    call<K extends keyof M & string>(method: K, args: M[K]["args"]): Promise<M[K]["result"]>;
    on<K extends keyof E & string>(event: K, handler: (args: E[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
    proceed(need: { hop: string }): void;
}
/** This page's app's client plugin: one connection per page. */
export function clientPlugin<M extends MethodMap = MethodMap, E = Record<string, object>>(): ClientPlugin<M, E>;
/** The account's rounds; at Favor's own address only the way to sign in is used. */
export const account: { signIn(): Promise<void> };
/** Whether this page is the top of its own tab (not in the dock's frame). */
export function ownsTab(): boolean;
/** An app's page in the dock (packages/user/Supervisor/DOCK-APPS.md). */
export const dock: {
    app: string;
    readonly framed: boolean;
    readonly ready: Promise<{ account: string | null; supervisor: boolean } | null>;
    open(app: string, path?: string): void;
    onRoute(handler: (path: string) => void): void;
    /** Whether this page is shown to the person now (in the dock: in front, and the dock's tab shown). */
    visible(): boolean;
    onVisibility(handler: (visible: boolean) => void): () => void;
    /** `work` every `ms` while the page is shown; once at once when it is shown again. */
    every(ms: number, work: () => void): () => void;
};
