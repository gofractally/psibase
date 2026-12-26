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
    /** Whether the page is the top of its tab (the shared library's `ownsTab`); false: it is in Home's frame. */
    ownsTab: boolean;
    /** What the dock answers when the page asks to go on to another page of its app (the shared library's `dock.go`). */
    go: (href: string) => Promise<void>;
} = {
    hooks: {},
    change: () => {},
    functionCall: async () => undefined,
    preLoadPlugins: async () => {},
    read: async () => undefined,
    ownsTab: true,
    go: async () => {},
};
