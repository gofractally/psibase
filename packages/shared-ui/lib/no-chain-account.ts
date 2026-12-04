// Whether a page may ask the network's branding service for the network's
// name and logo. Branding is a chain service behind the identity gate: it
// answers a chain account that is entered on the page's host and nobody
// else. A page of the node's own (a host named `x-…`, such as the node's
// admin pages) is never entered as a chain account, and a visitor who is
// signed out is not either: there the question is not asked at all (no
// request, nothing to wait for), and the page shows the network's host name.
//
// This file imports nothing, so that its test reads it as it is
// (packages/local/XAdmin/ui/test/branding-ask.test.mjs).

/** A host of the node's own services: its first label starts with `x-`. */
export const isNodeOwnHost = (hostname: string): boolean => hostname.split(".")[0].startsWith("x-");

/** The network's host name, from a host of it: the host without its first label (or itself, where it has one label). */
export const networkHostName = (hostname: string): string => hostname.split(".").slice(1).join(".") || hostname;

/**
 * What a page of the node's own shows where the network's name would be:
 * the node's host, with the producer's name before it where it has one.
 * `rootHost`: the node's word for its root host, where it gives one (the
 * admin's sign-in state); without it, the page's own host less its first
 * label. Never empty and never a placeholder: a page always has a host.
 */
export const hostHeading = (hostname: string, rootHost: string | undefined, producer: string | undefined): string => {
    const host = rootHost || networkHostName(hostname);
    return producer ? `${producer}@${host}` : host;
};

/**
 * Whether branding is asked. `entered`: who the page's host is entered as,
 * as common-lib's `account` says: a name, `null` for nobody, `undefined`
 * where it is not known (then it is asked, as before: nothing is concluded
 * from not knowing).
 */
export const asksBranding = (hostname: string, entered: string | null | undefined): boolean => !isNodeOwnHost(hostname) && entered !== null;
