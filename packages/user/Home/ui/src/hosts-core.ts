// A HOST OUTSIDE THE NETWORK, for an app in the dock (main.ts, "a host
// outside the network"). The owner's rule (2026-12-12): an app's page may
// contact a host's domain itself only where that domain is under the
// network's own; any other host, the person asks to add, and HOME approves:
// per app, per domain, kept with the account's other per-app settings, and
// taken back in Settings. An app cannot approve a domain for itself: the
// question is drawn by the dock, in its own bar, and only the person's
// press on it writes the setting.
//
// THE DOCK MAKES NO REQUEST TO A HOST (it did once; that path is gone). A
// request to a host is made by the supervisor's own page for a plugin
// (`host::outside`), for a host on the supervisor's list
// (packages/local/XFiles/XFILES.md, "Reaching a host: one path"). What is
// here is the question and its rule, with nothing of the page in it.

/** The most domains an account approves for one app. */
export const MAX_HOSTS = 16;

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
 *     domain REGISTERED BY A HOST THE ACCOUNT ITSELF LISTS (`ownHosts`) is put to the person, with that host's
 *     account named.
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

/** The most of an account's own list of hosts the dock reads. */
export const MAX_OWN_HOSTS = 16;
/**
 * WHICH OF A DOMAIN'S CLAIMANTS THE PERSON MAY BE ASKED ABOUT: those the account itself lists as its hosts in the
 * registry (`mine`: its `hosts_of`, the first sixteen). None: the domain is some other host's, and no question is
 * drawn (main.ts `askHost` answers "not-your-host").
 */
export const ownHosts = (claimants: string[], mine: string[]): string[] => {
    const own = new Set(mine.slice(0, MAX_OWN_HOSTS));
    return claimants.filter((account) => own.has(account));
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
