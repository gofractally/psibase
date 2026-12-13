// THE ONE PLACE a request to a host leaves the Files page.
//
// The owner's rule: the page contacts a host's domain directly if it is under
// the same domain as the page (the network's root); any other domain only
// after the person asked to add that host and HOME approved it, and then
// Home makes the request. "Same domain" decides ONLY whether Home's approval
// is needed. It never decides whether a name is a host: every account's
// site is `<account>.<root>`, so a name under the root proves nothing.
//
// So, whatever the path:
//  - `ask` (no token, nothing of the person's: a ping, whoami, a challenge
//    with a nonce) goes only to a domain the Hosts registry lists;
//  - `send` (a signed statement, a token, sealed files) goes only to a
//    domain VERIFIED in this session: the registry lists it for the account
//    the node names and the node signed the challenge with that account's
//    key on chain (the client plugin's `host_open` said `ok`).
// Nothing else in the page calls `fetch` for a host.

export type HostRequest = {
    method: "GET" | "POST";
    /** Begins with `/`. */
    path: string;
    body?: Uint8Array;
    /** A session's token (hex): sent as `Authorization: Bearer`. */
    token?: string;
    /** Ask for the record as JSON (a page shows it); else its bytes. */
    json?: boolean;
    /** `bytes=<from>-<to>`: part of what is read (`Range`). */
    range?: string;
};

export type HostAnswer = {
    status: number;
    /** The host's `X-Files-State` ("catching-up", …), or "". */
    state: string;
    body: Uint8Array;
    /** For a part (`range`): how long the whole is. */
    size?: number;
};

/** One request to `x-files.<domain>`: by the page's own fetch, or by Home. */
export type Transport = (domain: string, request: HostRequest) => Promise<HostAnswer>;

/** A domain as the registry keeps one: lower case letters, digits and `-` in at least two labels; no port, no dot at the end. */
export const isDomain = (name: string): boolean =>
    name.length <= 253 &&
    name.split(".").length >= 2 &&
    name.split(".").every((label) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(label));

/**
 * Whether `domain` is the network's root or under it. `root`: the domain the
 * network is served under (this page is `<app>.<root>`), with no port.
 * Exact labels: `evil-psinet.example` is not under `psinet.example`, nor is
 * `psinet.example.evil.com`. A name that is not a registry domain (upper
 * case, a port, a dot at the end, anything else) is under nothing.
 */
export const sameRoot = (root: string, domain: string): boolean =>
    isDomain(root) && isDomain(domain) && (domain === root || domain.endsWith(`.${root}`));

/** The network's root from the host this page is served at (`ipfs.<root>[:port]`). */
export const rootOf = (pageHost: string): string => {
    const name = pageHost.split(":")[0].toLowerCase();
    return name.includes(".") ? name.slice(name.indexOf(".") + 1) : name;
};

export class NotAllowed extends Error {
    constructor(
        readonly domain: string,
        /** "not-a-host" | "not-verified" | "not-approved" */
        readonly reason: string,
        message: string,
    ) {
        super(message);
    }
}

export type SeamOptions = {
    /** The network's root (`rootOf(location.host)`). */
    root: string;
    /** The page's own fetch: used only for a domain under the root. */
    direct: Transport;
    /** Home's fetch for an approved outside domain; it refuses (throws `NotAllowed` "not-approved") one the person has not approved. */
    viaHome: Transport;
    /** Whether the Hosts registry lists `domain` for any account (the chain's word, through the person's own node). */
    registered: (domain: string) => Promise<boolean>;
};

export class Seam {
    private verified = new Set<string>();
    private listed = new Map<string, boolean>();
    /** Every request that left, for the tests and the page's own count. */
    sent: { domain: string; path: string; how: "direct" | "home" }[] = [];

    constructor(private options: SeamOptions) {}

    needsApproval(domain: string): boolean {
        return !sameRoot(this.options.root, domain);
    }

    /** The plugin verified `domain` (`host_open` answered `ok` for it). Nothing else calls this. */
    markVerified(domain: string): void {
        this.verified.add(domain);
    }
    forget(domain: string): void {
        this.verified.delete(domain);
        this.listed.delete(domain);
    }
    isVerified(domain: string): boolean {
        return this.verified.has(domain);
    }

    private async go(domain: string, request: HostRequest): Promise<HostAnswer> {
        const direct = sameRoot(this.options.root, domain);
        this.sent.push({ domain, path: request.path, how: direct ? "direct" : "home" });
        return (direct ? this.options.direct : this.options.viaHome)(domain, request);
    }

    private async isListed(domain: string): Promise<boolean> {
        if (!isDomain(domain)) return false;
        // (A yes is kept for the session; a no is asked again: a host may register.)
        if (this.listed.get(domain)) return true;
        const listed = await this.options.registered(domain);
        if (listed) this.listed.set(domain, true);
        return listed;
    }

    /** A question that carries nothing of the person's. Only to a domain the registry lists. */
    async ask(domain: string, request: HostRequest): Promise<HostAnswer> {
        if (request.token) throw new Error("a token is sent with send");
        if (!(await this.isListed(domain)))
            throw new NotAllowed(domain, "not-a-host", `${domain} is not a registered host's domain`);
        return this.go(domain, request);
    }

    /** Anything of the person's. Only to a domain verified in this session. */
    async send(domain: string, request: HostRequest): Promise<HostAnswer> {
        if (!this.verified.has(domain))
            throw new NotAllowed(domain, "not-verified", `${domain} has not been verified: nothing is sent to it`);
        return this.go(domain, request);
    }
}

/**
 * The page's own fetch to a host under the root. `scheme` and `port` are the
 * page's own (a development network is served over http on a port; a
 * registered domain carries neither).
 */
/**
 * THE VERSION OF A HOST'S DOORS this library speaks (`xfiles_wire::PATH`): every request goes under it, and a
 * transport is the one place that writes it (a `HostRequest`'s path is the door's own, "/ping"). A host serves a
 * later version beside this one.
 */
export const DOORS = "/v1";
/** A door's address at a host, as a transport asks for it. */
export const doorPath = (path: string): string => `${DOORS}${path}`;

// TO BE REMOVED, with nothing kept beside the one path (XFILES.md, "Reaching a host: one path, enforced in one
// place"): WHEN the dock can write the supervisor's outside list (a call on the dock's own channel) AND the
// supervisor's /outside.html can be run on a development network. From then a request to a host is made by that
// page alone, for a plugin (`host::outside`), and this goes. Nothing new is to be built on it.
export const directTransport =
    (scheme: string, port: string, fetcher: typeof fetch = fetch): Transport =>
    async (domain, request) => {
        const headers: Record<string, string> = {};
        if (request.token) headers.Authorization = `Bearer ${request.token}`;
        if (request.json) headers.Accept = "application/json";
        if (request.body) headers["Content-Type"] = "application/octet-stream";
        if (request.range) headers.Range = request.range;
        const answer = await fetcher(`${scheme}//x-files.${domain}${port ? `:${port}` : ""}${doorPath(request.path)}`, {
            method: request.method,
            headers,
            body: request.body as BodyInit | undefined,
            credentials: "omit",
            cache: "no-store",
            redirect: "error",
            referrerPolicy: "no-referrer",
        });
        return {
            status: answer.status,
            state: answer.headers.get("X-Files-State") ?? "",
            body: new Uint8Array(await answer.arrayBuffer()),
            size: Number(/\/(\d+)$/.exec(answer.headers.get("Content-Range") ?? "")?.[1] ?? NaN) || undefined,
        };
    };
