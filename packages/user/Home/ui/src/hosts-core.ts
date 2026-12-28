import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// A HOST, for an app in the dock (main.ts, "a host"). ONE RULE: an app's
// plugin reaches a host, under the network's root or outside it, only where
// the person's list at the supervisor has a line for (the app, the host)
// (packages/local/XFiles/XFILES.md, "Reaching a host: one path";
// Supervisor OUTSIDE-HOSTS.md). ONLY THE PERSON'S PRESS ON THE DOCK'S OWN
// QUESTION WRITES A LINE: an app cannot approve a host for itself. The
// question is drawn in the dock's bar, and "Allow" is sent to the
// supervisor on the dock's own channel. A refusal is kept by the dock, in
// the account's settings. Lines are listed and taken back in Settings.
//
// THE DOCK MAKES NO REQUEST TO A HOST, and keeps no list of approvals of
// its own: the supervisor's list is the only one. This file is the rule of
// the question, with nothing of the page in it.

/** The most domains of one app kept among the account's refusals. */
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

/** The account's approvals, app by app. */
export type Approved = Record<string, string[]>;

/**
 * The domains kept for `app`: ITS OWN ENTRY, or none. (The record is a plain object as the settings hand it, and a
 * plain object carries `constructor`, `toString` and the like by itself: a name every object carries is no entry.)
 */
const domainsOf = (approved: Approved | undefined, app: string): string[] => (approved !== undefined && Object.prototype.hasOwnProperty.call(approved, app) ? approved[app] : []);

export const mayContact = (approved: Approved | undefined, app: string, domain: string): boolean => domainsOf(approved, app).includes(domain);

export const withApproval = (approved: Approved | undefined, app: string, domain: string): Approved => {
    const now = domainsOf(approved, app);
    return { ...approved, [app]: now.includes(domain) ? now : [...now, domain].slice(-MAX_HOSTS) };
};

export const withoutApproval = (approved: Approved | undefined, app: string, domain: string): Approved => {
    const left = domainsOf(approved, app).filter((d) => d !== domain);
    const rest = Object.fromEntries(Object.entries(approved ?? {}).filter(([name]) => name !== app));
    return left.length ? { ...rest, [app]: left } : rest;
};

/**
 * WHAT THE DOCK DOES WITH AN APP'S "may I contact this host" (main.ts `askHost`), before anybody is asked anything:
 *
 *   - `allowed`: the supervisor's list has the line for (app, the host of the domain) already (`hasLine`);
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
export const allowStep = (asked: { allowed: boolean; refused: Approved | undefined; app: string; domain: string; ask: boolean; inFront: boolean; busy: boolean; pressed: boolean }): AllowStep => {
    if (asked.allowed) return "allowed";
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

/**
 * WHAT BECOMES OF THE QUESTION THAT IS UP (`asked`: the account it was put to, and when it appeared).
 *   - THE ACCOUNT IN FRONT CHANGED: the question GOES, at once. The moment its buttons take no press is against a
 *     page that times a press, not a reason to keep it: left up, a press would write a line for the NEW account,
 *     for a host the one before listed as its own.
 *   - A PRESS: while the buttons are held, nothing; for another account than the one asked (the question outlived
 *     it some other way), the question goes and nothing is written; else it is answered.
 * "go": the question is taken down, the app is told no, and NOTHING is kept (nobody refused).
 */
export type QuestionStep = "keep" | "go" | "answer";
export const questionStep = (asked: { as: string; since: number } | undefined, what: { account: true } | { press: true; who: string | undefined; now: number; holdMs: number }): QuestionStep => {
    if (!asked) return "keep";
    if ("account" in what) return "go";
    if (what.who !== asked.as) return "go";
    return what.now - asked.since < what.holdMs ? "keep" : "answer";
};

/** The most accounts the question names for one domain. */
export const MAX_CLAIMANTS = 4;
/**
 * The accounts that registered a domain as theirs, from what the Hosts app's plugin answered (`claimants`): account
 * names and nothing else. None, when the answer is not a list of them: a domain the registry cannot be read for is
 * a domain nobody is asked about.
 */
export const claimantsOf = (answer: unknown): string[] => {
    if (!Array.isArray(answer) || !answer.every((name) => typeof name === "string" && accountNamePattern.test(name))) return [];
    return [...new Set(answer as string[])];
};

/** A LINE of the supervisor's list of outside hosts: `app`'s page, through `via`'s plugin, may contact `host`; added at `at` (ms). */
export type OutsideLine = { app: string; via: string; host: string; at: number };
/** The host a line names for a host of files at `domain`: `x-files.<domain>`, with no port, path or scheme. The dock writes no other form. */
export const hostOf = (domain: string): string => `x-files.${domain}`;
/** The domain of a line's host where it is a host of files; else undefined. */
export const domainOf = (host: string): string | undefined => (host.startsWith("x-files.") && isHostDomain(host.slice(8)) ? host.slice(8) : undefined);
const ACCOUNT = accountNamePattern;
/**
 * What is taken of the supervisor's answer to `outside-list` for `app`: lines of that app and nothing else, each
 * of the form of one. An answer that is not a list is no lines.
 */
export const linesOf = (answer: unknown, app: string): OutsideLine[] => {
    if (!Array.isArray(answer)) return [];
    return answer
        .filter((l): l is OutsideLine => !!l && typeof l === "object" && l.app === app && typeof l.via === "string" && ACCOUNT.test(l.via) && typeof l.host === "string" && /^[a-z0-9.-]{3,253}(:\d{1,5})?$/.test(l.host) && typeof l.at === "number")
        .map((l) => ({ app: l.app, via: l.via, host: l.host, at: l.at }))
        .slice(0, 256);
};
/** Whether the list has the line the dock's question writes: `app`'s own plugin, the host of files at `domain`. */
export const hasLine = (lines: OutsideLine[], app: string, domain: string): boolean => lines.some((l) => l.app === app && l.via === app && l.host === hostOf(domain));

/**
 * THE SUPERVISOR'S LIST, AS SETTINGS SHOWS IT: the lines of each of the account's apps, as they were last read from the
 * supervisor. The dock keeps no list of its own: this is what was last read, for drawing, and is nothing an app is
 * answered from.
 *   `due`: said where Settings draws the section. The lines are read where what is held is not this account's, or not
 *   of the apps the dock has now; else nothing is asked.
 *   `read`: read again whatever is held (a line was taken back).
 *   `shown`: the lines to draw, for who is signed in now; another account's are never shown.
 *   `unread`: WHAT WAS READ HOLDS NO LONGER, because the supervisor's records were erased (erase-core.ts). The lines
 *   are shown no longer, at once; they are read again when the section is next drawn, which is at once where it is the
 *   one in view (whoever draws is told); and an answer to an asking from before the erasing is not kept.
 * NOTHING HERE RUNS ON A CLOCK, and nothing asks by itself.
 */
export const linesKept = (deps: {
    /** Who is signed in. */
    who(): string | null;
    /** The apps the dock has now. */
    apps(): readonly string[];
    /** The supervisor's lines for these apps, once it has answered for each. Undefined: there is nobody to ask yet. */
    list(apps: readonly string[]): Promise<OutsideLine[]> | undefined;
    /** What is to be drawn may be another now. */
    changed(): void;
}) => {
    let lines: OutsideLine[] = [];
    let linesFor = "";
    /** How many apps the list was last asked for: asked again when the dock's apps are read. */
    let linesOf = -1;
    /** How often the supervisor's records were erased: what was asked before the last time is not kept. */
    let erased = 0;
    const read = () => {
        const as = deps.who();
        if (!as) return;
        const asked = [...deps.apps()];
        const answer = deps.list(asked);
        if (!answer) return;
        if (linesFor !== as) lines = [];
        linesFor = as;
        linesOf = asked.length;
        const then = erased;
        void answer.then((all) => {
            if (deps.who() !== as || erased !== then) return;
            lines = all;
            deps.changed();
        });
    };
    return {
        due() {
            if (linesFor !== deps.who() || linesOf !== deps.apps().length) read();
        },
        read,
        shown: (): readonly OutsideLine[] => (linesFor === deps.who() ? lines : []),
        unread() {
            lines = [];
            linesOf = -1;
            erased++;
            deps.changed();
        },
    };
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
