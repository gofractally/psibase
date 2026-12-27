// What the stand-ins answer with: set by a test before the page is shown.
/* eslint-disable @typescript-eslint/no-explicit-any */
export const world: {
    /** The hooks the page calls (`/hooks.js`): a test's own. */
    hooks: Record<string, (...args: any[]) => any>;
    /** Tells the page who is signed in (the shared library's `account.on("change")`). */
    change: (who: string | null) => void;
    /** What the supervisor answers a call of the service's plugin (`getSupervisor().functionCall`). */
    functionCall: (call: { service: string; plugin: string; intf: string; method: string; params: unknown[] }) => Promise<any>;
    /** What loading a plugin answers (`getSupervisor().preLoadPlugins`). */
    preLoadPlugins: (plugins: { service: string; plugin: string }[]) => Promise<void>;
    /** What the service's client plugin answers a read (`clientPlugin().call`), as that plugin gives it. */
    read: (method: string, args: Record<string, unknown>) => Promise<any>;
    /** Tells the page that it is shown, or no longer (the shared library's `dock.onVisibility`). */
    shown: (shown: boolean) => void;
    /**
     * The service's client plugin as a live query meets it (`clientPlugin().live`, `.onState`, `.onSession`): a
     * test's own. As it stands nobody is said to be signed in at the plugin, so no query is opened.
     */
    plugin: {
        live: (query: Uint8Array, onItem: (item: any) => void, onEnd?: (error?: string) => void) => () => void;
        onState: (handler: (state: any) => void) => () => void;
        onSession: (handler: (state: any) => void) => () => void;
    };
} = {
    hooks: {},
    change: () => {},
    functionCall: async () => undefined,
    preLoadPlugins: async () => {},
    read: async () => undefined,
    shown: () => {},
    plugin: { live: () => () => {}, onState: () => () => {}, onSession: () => () => {} },
};
