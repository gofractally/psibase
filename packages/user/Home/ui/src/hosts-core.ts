// A HOST OUTSIDE THE NETWORK, for an app in the dock (main.ts, "a host
// outside the network"). The owner's rule (2026-12-12): an app's page may
// contact a host's domain itself only where that domain is under the
// network's own; any other host, the person asks to add, and HOME approves:
// per app, per domain, kept with the account's other per-app settings, and
// taken back in Settings. An app cannot approve a domain for itself: the
// question is drawn by the dock, in its own bar, and only the person's
// press on it writes the setting.
//
// After that the app's requests to that domain are made HERE, by the dock,
// one at a time by message: the app's page has no way of its own to the
// domain (its content policy names none), and the dock makes a request only
// for (the app that asks, a domain the account approved for it). This file
// is the rule, with nothing of the page in it.

/** The most domains an account approves for one app. */
export const MAX_HOSTS = 16;
/** The most a request's body may be: one block of a file (1 MiB) and a little. */
export const MAX_HOST_BODY = 1048576 + 4096;
/** The most an answer's body may be: the same. */
export const MAX_HOST_ANSWER = 1048576 + 4096;
/** How long one exchange may take. */
export const HOST_WAIT_MS = 30_000;

/** A domain as the Hosts registry keeps one: lower case, at least two labels of letters, digits and `-`; no port, no dot at the end. */
export const isHostDomain = (name: unknown): name is string =>
    typeof name === "string" &&
    name.length <= 253 &&
    name.split(".").length >= 2 &&
    name.split(".").every((label) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(label));

/** The network's root, from where the dock is served (`home.<root>[:port]`). */
export const rootOf = (host: string): string => {
    const name = host.split(":")[0].toLowerCase();
    return name.slice(name.indexOf(".") + 1);
};

/** Whether `domain` is the network's root or under it, by whole labels. Such a domain is the app's own to contact: the dock is not asked. */
export const underRoot = (domain: string, where: { host: string }): boolean => {
    const root = rootOf(where.host);
    return isHostDomain(domain) && (domain === root || domain.endsWith(`.${root}`));
};

/** A domain the dock may be asked about: a host's domain that is NOT under this network's. */
export const isOutsideDomain = (domain: unknown, where: { host: string }): domain is string => isHostDomain(domain) && !underRoot(domain, where);

/** The account's approvals, app by app. */
export type Approved = Record<string, string[]>;

export const mayContact = (approved: Approved | undefined, app: string, domain: string): boolean => !!approved?.[app]?.includes(domain);

export const withApproval = (approved: Approved | undefined, app: string, domain: string): Approved => {
    const now = approved?.[app] ?? [];
    return { ...approved, [app]: now.includes(domain) ? now : [...now, domain].slice(-MAX_HOSTS) };
};

export const withoutApproval = (approved: Approved | undefined, app: string, domain: string): Approved => {
    const left = (approved?.[app] ?? []).filter((d) => d !== domain);
    const rest = Object.fromEntries(Object.entries(approved ?? {}).filter(([name]) => name !== app));
    return left.length ? { ...rest, [app]: left } : rest;
};

/**
 * WHAT THE DOCK DOES WITH AN APP'S "may I contact this host" (main.ts `askHost`), before anybody is asked anything:
 *
 *   - `allowed`: the account approved (app, domain) already;
 *   - `refused-before`: the person pressed "Don't allow" for (app, domain). IT IS NOT ASKED AGAIN, however often
 *     the app asks: only the person, in Settings, takes a refusal back;
 *   - `not-asked`: the app did not ask for a question, is not the app in front, or another question is up;
 *   - `no-press`: the browser does not say that the person pressed something a moment ago. A page's script cannot
 *     bring the question up on its own, on a timer or again and again. (`pressed` is the DOCK's reading of its own
 *     `navigator.userActivation.isActive`, which a press inside the app's frame sets for the pages above it and
 *     which no script can set. A browser that does not say is taken as no press.);
 *   - `look-up`: none of these. The dock now reads the Hosts registry for the domain (`claimantsOf`), and only a
 *     domain SOME HOST REGISTERED is put to the person, with that host's account named.
 */
export type AllowStep = "allowed" | "refused-before" | "not-asked" | "no-press" | "look-up";
export const allowStep = (asked: { approved: Approved | undefined; refused: Approved | undefined; app: string; domain: string; ask: boolean; inFront: boolean; busy: boolean; pressed: boolean }): AllowStep => {
    if (mayContact(asked.approved, asked.app, asked.domain)) return "allowed";
    if (mayContact(asked.refused, asked.app, asked.domain)) return "refused-before";
    if (!asked.ask || !asked.inFront || asked.busy) return "not-asked";
    if (!asked.pressed) return "no-press";
    return "look-up";
};

/**
 * WHETHER THE PERSON PRESSED SOMETHING A MOMENT AGO, as this page's browser says it (`navigator`). FAILS CLOSED:
 * only the browser's own `true` is a press. A browser that has no `userActivation`, or says anything else, is
 * taken as no press: no question is drawn and no host is added there. (Written for Chromium; Safari and Firefox
 * are not verified, and where they do not report a press in a framed app to the page above, a person on them
 * cannot add a host until that is.)
 */
export const pressedNow = (nav: { userActivation?: { isActive?: unknown } | null } | null | undefined): boolean => nav?.userActivation?.isActive === true;

/** The most accounts the question names for one domain. */
export const MAX_CLAIMANTS = 4;
/**
 * The accounts that registered a domain as theirs, from what the Hosts app's plugin answered (`claimants`): account
 * names and nothing else. None, when the answer is not a list of them: a domain the registry cannot be read for is
 * a domain nobody is asked about.
 */
export const claimantsOf = (answer: unknown): string[] => {
    if (!Array.isArray(answer) || !answer.every((name) => typeof name === "string" && /^[a-z0-9-]{1,18}$/.test(name))) return [];
    return [...new Set(answer as string[])];
};

/** What is taken of approvals read from anywhere: apps that are apps, domains that are domains. */
export const cleanApproved = (value: unknown, isApp: (name: string) => boolean): Approved | undefined => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
    return Object.fromEntries(
        Object.entries(value as Record<string, unknown>)
            .filter((entry): entry is [string, unknown[]] => isApp(entry[0]) && Array.isArray(entry[1]))
            .map(([app, domains]) => [app, [...new Set(domains.filter(isHostDomain))].slice(0, MAX_HOSTS)] as const)
            .filter(([, domains]) => domains.length > 0)
            .slice(0, 64),
    );
};

// TO BE REMOVED, with nothing kept beside the one path (XFILES.md, "Reaching a host: one path, enforced in one
// place"): WHEN the dock can write the supervisor's outside list (a call on the dock's own channel) AND the
// supervisor's /outside.html can be run on a development network. From then a request to a host is made by that
// page alone, for a plugin (`host::outside`), and everything below this line goes, and `Approved` as the allowlist with it (the supervisor's list replaces it). Nothing new is to be built on it.
/** One request an app asks the dock to make. */
export type HostRequest = { domain: string; method: "GET" | "POST"; path: string; token?: string; json: boolean; body?: ArrayBuffer; range?: string };

/**
 * A part the dock asks for: `bytes=<first>-<last>`, in order and no longer than one answer may be; or
 * `bytes=<first>-` (to where the host ends its answer: the answer is read to the same bound and no further).
 */
export const isHostRange = (range: unknown): range is string => {
    const m = typeof range === "string" ? /^bytes=(\d{1,15})-(\d{1,15})?$/.exec(range) : null;
    return !!m && (m[2] === undefined || (Number(m[2]) >= Number(m[1]) && Number(m[2]) - Number(m[1]) < MAX_HOST_ANSWER));
};

/** How long the whole is, from a part's `Content-Range` (`bytes a-b/<size>`); undefined: the host did not say. */
export const wholeSize = (contentRange: string | null): number | undefined => {
    const m = /^bytes \d+-\d+\/(\d{1,15})$/.exec(contentRange ?? "");
    return m ? Number(m[1]) : undefined;
};

/**
 * What an app asked, as a request the dock would make; or, in words, why it
 * is not one. Only `GET` and `POST`; a path of the host's own (it begins
 * with one `/`, has no `\`, no control character, and is not an address);
 * a token of hex digits; a body of bytes within the bound; a part
 * (`range`) only of a `GET`, and no longer than one answer.
 */
export const hostRequest = (m: { domain?: unknown; method?: unknown; path?: unknown; token?: unknown; json?: unknown; body?: unknown; range?: unknown }, where: { host: string }): HostRequest | string => {
    if (!isOutsideDomain(m.domain, where)) return "not a domain outside this network";
    if (m.method !== "GET" && m.method !== "POST") return "only GET and POST";
    if (typeof m.path !== "string" || m.path.length > 512 || !/^\/[A-Za-z0-9._~\-/?=&%]*$/.test(m.path) || m.path.startsWith("//")) return "not a path";
    if (m.token !== undefined && (typeof m.token !== "string" || !/^[0-9a-f]{64}$/.test(m.token))) return "not a token";
    if (m.body !== undefined && !(m.body instanceof ArrayBuffer)) return "a body is bytes";
    if (m.body && m.body.byteLength > MAX_HOST_BODY) return "a body is at most one block";
    if (m.body && m.method === "GET") return "a GET has no body";
    if (m.range !== undefined && (m.method !== "GET" || !isHostRange(m.range))) return "a part is asked of a GET, as bytes=first-last, at most one block";
    return { domain: m.domain, method: m.method, path: m.path, ...(typeof m.token === "string" ? { token: m.token } : {}), json: m.json === true, ...(m.body ? { body: m.body } : {}), ...(typeof m.range === "string" ? { range: m.range } : {}) };
};

/**
 * Where a request goes: `https://x-files.<domain><path>` and nowhere else.
 * ON A DEVELOPMENT NETWORK ONLY (the dock itself is served over plain http
 * from a name under `localhost`): plain http, and the port the developer
 * wrote for that domain (`ports`), since a registered domain carries none.
 */
export const hostUrl = (request: Pick<HostRequest, "domain" | "path">, where: { protocol: string; host: string }, ports: Record<string, number> = {}): string => {
    const development = where.protocol === "http:" && /(^|\.)localhost(:\d+)?$/.test(where.host);
    const port = development ? ports[request.domain] : undefined;
    return `${development ? "http" : "https"}://x-files.${request.domain}${port ? `:${port}` : ""}${request.path}`;
};

/** The developer's ports for outside domains (`hostUrl`): read only on a development network, from this device. */
export const devPorts = (text: string | null): Record<string, number> => {
    try {
        const value = JSON.parse(text ?? "{}") as Record<string, unknown>;
        return Object.fromEntries(Object.entries(value).filter((entry): entry is [string, number] => isHostDomain(entry[0]) && Number.isInteger(entry[1]) && (entry[1] as number) > 0 && (entry[1] as number) < 65536));
    } catch {
        return {};
    }
};

/** How the dock makes the request: no cookie, no credential of this network, no redirect followed, nothing kept, no referrer. */
export const hostFetchInit = (request: HostRequest, signal?: AbortSignal): RequestInit => ({
    method: request.method,
    headers: {
        ...(request.token ? { Authorization: `Bearer ${request.token}` } : {}),
        ...(request.json ? { Accept: "application/json" } : {}),
        ...(request.body ? { "Content-Type": "application/octet-stream" } : {}),
        ...(request.range ? { Range: request.range } : {}),
    },
    ...(request.body ? { body: request.body } : {}),
    credentials: "omit",
    cache: "no-store",
    redirect: "error",
    referrerPolicy: "no-referrer",
    ...(signal ? { signal } : {}),
});
