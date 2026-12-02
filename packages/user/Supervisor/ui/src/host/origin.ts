// Which app a page is, from its origin. This file imports nothing: the
// host-only frame (../host-entry.ts) must not load the legacy supervisor's
// utilities (../utils.ts), which start its network queries when they are
// imported. `serviceFromOrigin` there is the same function, kept there so
// that the legacy frame's files are as they were.

/**
 * The app whose page `callerOrigin` is: the first label of its host, if the
 * rest of the host (and the port) is this document's own network. Undefined
 * for an origin of another network.
 */
export const serviceFromOrigin = (callerOrigin: string): string | undefined => {
    const extractRootDomain = (origin: string): string => {
        const url = new URL(origin);
        const parts = url.hostname.split(".");
        parts.shift();
        return `${parts.join(".")}${url.port ? ":" + url.port : ""}`;
    };

    const callerRoot = extractRootDomain(callerOrigin);
    const myRoot = extractRootDomain(window.origin);

    return callerRoot === myRoot
        ? new URL(callerOrigin).hostname.split(".")[0]
        : undefined;
};
