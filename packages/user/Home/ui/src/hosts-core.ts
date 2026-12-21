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
//
// ANY https SERVER (the owner, 20 Dec 2026, relayed: "allow https to any
// host (Home must still approve)"). A person may be asked about any host the
// supervisor's list can hold, a port with it, UNDER THE SAME GUARDS. What
// differs is the sentence, which says only what the Hosts registry knows
// (`hostVerdict`):
//   - the person's own registered host: the question about their files, and
//     the line `x-files.<domain>`, as before;
//   - registered as a host by others only: "contact", naming who registered
//     it; the line is the host as it was asked;
//   - nobody registered it: "contact ... a server outside the network;
//     nobody here vouches for it"; the line is the host as it was asked.
// NOT OPENED, and answered as before with no question: a name under
// `localhost` that is not the person's own host (loopback is the owner's to
// rule), a numbered host, the form of a host of files (`x-files.<domain>`,
// which only the question about files writes), and an unregistered name of
// this network itself. A REGISTRY THAT CANNOT BE READ REFUSES: nobody is told
// "nobody vouches" of a server the dock could not ask about.

/** The most domains of one app kept among the account's refusals. */
export const MAX_HOSTS = 16;

/** A domain as the Hosts registry keeps one: lower case, at least two labels of letters, digits and `-`; no port, no dot at the end. */
export const isHostDomain = (name: unknown): name is string =>
    typeof name === "string" &&
    name.length <= 253 &&
    name.split(".").length >= 2 &&
    name.split(".").every((label) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(label));

const LABEL = "[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?";
const HOST = new RegExp(`^${LABEL}(?:\\.${LABEL})+(?::[0-9]{1,5})?$`);
/**
 * A HOST AS THE SUPERVISOR'S LIST KEEPS ONE (Supervisor ui/src/host/outside.ts `hostFault`: the same rule, held to it
 * by hosts-core.test.ts): a DNS name of two labels or more in lower case, with an optional port, 1 to 65535, written
 * plainly. Not a numbered host (a name whose last label is a number), no user, no path. It is matched as written:
 * `a.example:8443` is not `a.example`.
 */
export const isOutsideHost = (host: unknown): host is string => {
    // (The first bound is on what the pattern is run over: no host it keeps out would pass the rest.)
    if (typeof host !== "string" || host.length > 259 || !HOST.test(host)) return false;
    const [name, port] = host.split(":");
    if (name.length > 253 || /^[0-9]+$/.test(name.slice(name.lastIndexOf(".") + 1))) return false;
    return port === undefined || (Number(port) >= 1 && Number(port) <= 65535 && String(Number(port)) === port);
};
/**
 * WHETHER A TEXT HAS THE FORM OF A HOST AT ALL, `name.name[:digits]` in lower case: what an app may NAME in a list of
 * hosts (hosts-list-core.ts `listOf`). It says nothing of whether anybody may be asked about it: a numbered host, a
 * name under `localhost` or a port that is none has the form, and is answered no with nobody asked.
 */
export const hasHostForm = (host: unknown): host is string => typeof host === "string" && host.length <= 259 && HOST.test(host);
/** A host's name: the host without its port. The Hosts registry keeps names, never a port. */
export const nameOf = (host: string): string => host.split(":")[0];
/**
 * A SERVER A PERSON MAY BE ASKED TO LET AN APP CONTACT: any host the supervisor's list keeps, BUT nothing under
 * `localhost` (loopback is not opened here), and nothing in the form of a host of files (`x-files.<domain>`: that
 * line is written by the question about the person's own host, `hostOf`, and by no other).
 */
export const isContactHost = (host: unknown): host is string => {
    if (!isOutsideHost(host)) return false;
    const labels = nameOf(host).split(".");
    return labels[labels.length - 1] !== "localhost" && labels[0] !== "x-files";
};
/**
 * WHAT AN APP MAY ASK THE DOCK ABOUT AT ALL (main.ts `askHost`): a domain as the Hosts registry keeps one, as before
 * (what the registry says of it decides, `hostVerdict`), or a server that may be contacted, its port with it. Anything
 * else is refused unasked, as before.
 */
export const mayBeAsked = (host: unknown): host is string => isHostDomain(host) || isContactHost(host);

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
 *   - `allowed`: the supervisor's list has the line for (app, the host of the domain) already (`hasLine`);
 *   - `refused-before`: the person pressed "Don't allow" for (app, domain). IT IS NOT ASKED AGAIN, however often
 *     the app asks: only the person, in Settings, takes a refusal back;
 *   - `not-asked`: the app did not ask for a question, is not the app in front, or another question is up;
 *   - `no-press`: the browser does not say that the person pressed something a moment ago. A page's script cannot
 *     bring the question up on its own, on a timer or again and again. (`pressed` is the DOCK's reading of its own
 *     `navigator.userActivation.isActive`, which a press inside the app's frame sets for the pages above it and
 *     which no script can set. A browser that does not say is taken as no press.);
 *   - `look-up`: none of these. The dock now reads the Hosts registry for the host's name (`hostLookUp`), and what
 *     it says decides whether the person is asked, and in which words (`hostVerdict`).
 * `domain` is the host as the app asked about it, its port with it: a refusal is kept, and looked for, as written.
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
 * THE HOLD AFTER AN ANSWER (ms), for the question about one host and for the question about a list alike. A PRESS ON
 * THE DOCK'S OWN ANSWER IS NOT A PRESS FOR THE NEXT QUESTION: the browser counts the person's press on "Allow",
 * "Don't allow" or the sheet's close as a press in this page for some seconds, and an app that asked again at once
 * would be heard on it, with no press of the person's in the app; a question closed with nothing kept, or asked
 * with another host's name each time, would so keep coming back. So for this long after any answer an ask from any
 * app is answered as one with no press is (`allowStep`, "no-press": nobody is asked, and a host that has its line
 * is still allowed). It is longer than a browser counts a press (five seconds in the engines the walk measures).
 * THE PROMISE: one question for each press the person made in the app.
 */
export const ANSWER_HOLD_MS = 5_500;
/** Whether an ask that came at `at` is inside the hold after the answer given at `answered` (undefined: none was given). */
export const inAnswerHold = (answered: number | undefined, at: number): boolean => answered !== undefined && at - answered < ANSWER_HOLD_MS;
/** WHETHER A PRESS COUNTS FOR AN ASK that came at `at`: the browser said the person pressed, and it is not the hold after an answer. */
export const pressCounts = (pressed: boolean, answered: number | undefined, at: number): boolean => pressed && !inAnswerHold(answered, at);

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
 * names and nothing else. An empty list is the registry's "nobody". UNDEFINED WHERE THE ANSWER IS NOT A LIST OF THEM:
 * that is not "nobody", it is a registry that could not be read, and nobody is asked about such a domain
 * (`hostVerdict`).
 */
export const claimantsOf = (answer: unknown): string[] | undefined => {
    if (!Array.isArray(answer) || !answer.every((name) => typeof name === "string" && accountNamePattern.test(name))) return undefined;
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
/**
 * Whether the list has a line the dock's question writes for `host`, as the app asked about it: `app`'s own plugin,
 * and either the host of files at that domain (`x-files.<domain>`; a domain has no port) or the host exactly as
 * written, its port with it. (What an app asks does not say which of the two it means.)
 */
export const hasLine = (lines: OutsideLine[], app: string, host: string): boolean => lines.some((l) => l.app === app && l.via === app && (l.host === host || (isHostDomain(host) && l.host === hostOf(host))));

/** The most of an account's own list of hosts the dock reads. */
export const MAX_OWN_HOSTS = 16;
/**
 * WHICH OF A DOMAIN'S CLAIMANTS ARE THE PERSON'S OWN HOSTS: those the account itself lists as its hosts in the
 * registry (`mine`: its `hosts_of`, the first sixteen). None: the domain is some other host's, and the person is
 * asked, at most, about contacting it (`hostVerdict`).
 */
export const ownHosts = (claimants: string[], mine: string[]): string[] => {
    const own = new Set(mine.slice(0, MAX_OWN_HOSTS));
    return claimants.filter((account) => own.has(account));
};

/** What is asked of the person: to let an app keep their FILES at their own host, or to let it CONTACT a server. */
export type HostKind = "files" | "contact";
/** The question: its kind, the host AS THE APP ASKED ABOUT IT (its port with it), and the accounts the sentence names (none: nobody registered it). */
export type HostQuestion = { kind: HostKind; host: string; claimants: string[] };
/** What the registry's answer makes of an ask: a question; no question, answered as before; or a registry that could not be read. */
export type HostVerdict = { ask: HostQuestion } | { no: "not-registered" | "not-your-host" } | { failed: true };
/** Whether the account's own list of hosts is needed: only a registered name WITHOUT a port can be a host of the person's files. */
export const readsOwnHosts = (host: string, registered: string[] | undefined): boolean => isHostDomain(host) && !!registered?.length;
/**
 * WHAT THE REGISTRY'S ANSWER MAKES OF AN ASK ABOUT `host` (one that `mayBeAsked`). `registered`: who registered the
 * host's NAME; `mine`: the account's own list of hosts; each undefined where it could not be read.
 *   - THE PERSON'S OWN HOST (a name without a port that a host of the account's own list registered): the question
 *     about their files, naming those hosts, as before.
 *   - REGISTERED BY OTHERS ONLY, or a registered name WITH A PORT: "contact", naming everybody who registered it.
 *   - NOBODY REGISTERED IT: "contact", naming nobody.
 * NO QUESTION, answered as before, for what may not be contacted (`isContactHost`) and for an unregistered name of
 * this network itself. A REGISTRY THAT COULD NOT BE READ, or the account's own list where it is needed, FAILS.
 */
export const hostVerdict = (host: string, where: { host: string }, read: { registered: string[] | undefined; mine: string[] | undefined }): HostVerdict => {
    const { registered, mine } = read;
    if (!registered) return { failed: true };
    if (readsOwnHosts(host, registered)) {
        if (!mine) return { failed: true };
        const own = ownHosts(registered, mine);
        if (own.length) return { ask: { kind: "files", host, claimants: own } };
    }
    if (!isContactHost(host)) return { no: registered.length ? "not-your-host" : "not-registered" };
    if (registered.length) return { ask: { kind: "contact", host, claimants: registered } };
    return underRoot(nameOf(host), where) ? { no: "not-registered" } : { ask: { kind: "contact", host, claimants: [] } };
};
/** THE HOST OF THE LINE "ALLOW" WRITES: for the person's files `x-files.<domain>`; for a server THE HOST THE PERSON WAS SHOWN, its port with it. */
export const lineHost = (question: { kind: HostKind; host: string }): string => (question.kind === "files" ? hostOf(question.host) : question.host);

/** What the look-up needs of the dock. */
export type HostDeps = {
    /** The supervisor's lines for the app; undefined where it gives no list. */
    lines(app: string): Promise<OutsideLine[] | undefined>;
    /** Who registered a name, by the Hosts registry; it rejects where that cannot be read. */
    claimants(name: string): Promise<string[]>;
    /** The account's own list of hosts; it rejects where that cannot be read. */
    myHosts(): Promise<string[]>;
    /** THE DOCK AS IT IS NOW, asked again after every wait: who is signed in, the app in front, whether a question is up, whether the registry is being read for another, the account's refusals, and when the person last answered a question about hosts (`ANSWER_HOLD_MS`). */
    now(): { who: string | undefined; front: string | undefined; asking: boolean; looking: boolean; refused: Approved | undefined; answered: number | undefined };
    /** The registry is being read (no other question is begun meanwhile), or no longer. */
    looking(on: boolean): void;
    /** The question is put to the person, now. */
    asks(question: HostQuestion): void;
    /** Where the dock is served from. */
    where: { host: string };
};
/** What a look-up came to. `silent`: the account changed while the list was read, and the app is told nothing. */
export type HostOutcome = { answer: "allowed" | "asked" | "failed" | "silent" } | { answer: "no"; why: Exclude<AllowStep, "allowed" | "look-up"> | "not-registered" | "not-your-host" };
/**
 * FROM AN APP'S "may I contact this host" TO THE QUESTION (main.ts `askHost`). `asked.pressed`: whether the person
 * pressed something a moment ago, read when the app asked (the answers awaited here come after the browser forgot);
 * `asked.at`: when that was; `asked.as`: who was signed in then.
 *   1. The supervisor's list: a host that has its line is allowed, with no press and whichever app is in front.
 *   2. The guards (`allowStep`): only the app in front, one question at a time, only after a press, never again after
 *      "Don't allow"; and a press does not count in the hold after an answer (`ANSWER_HOLD_MS`). Nothing of the
 *      registry is read for what they stop.
 *   3. The registry, for the host's NAME, and the account's own list where it is needed; meanwhile the dock is busy.
 *   4. As things are THEN: the same account, the same app in front, no other question up. Then `hostVerdict`.
 */
export const hostLookUp = async (asked: { app: string; host: string; ask: boolean; pressed: boolean; at: number; as: string }, deps: HostDeps): Promise<HostOutcome> => {
    const lines = await deps.lines(asked.app);
    const before = deps.now();
    if (before.who !== asked.as) return { answer: "silent" };
    const step = allowStep({ allowed: !!lines && hasLine(lines, asked.app, asked.host), refused: before.refused, app: asked.app, domain: asked.host, ask: asked.ask, inFront: asked.app === before.front, busy: before.asking || before.looking, pressed: pressCounts(asked.pressed, before.answered, asked.at) });
    if (step === "allowed") return { answer: "allowed" };
    if (step !== "look-up") return { answer: "no", why: step };
    deps.looking(true);
    const registered = await deps.claimants(nameOf(asked.host)).catch(() => undefined);
    const mine = readsOwnHosts(asked.host, registered) ? await deps.myHosts().catch(() => undefined) : [];
    deps.looking(false);
    const after = deps.now();
    if (after.who !== asked.as || after.front !== asked.app || after.asking) return { answer: "no", why: "not-asked" };
    const verdict = hostVerdict(asked.host, deps.where, { registered, mine });
    if ("failed" in verdict) return { answer: "failed" };
    if ("no" in verdict) return { answer: "no", why: verdict.no };
    deps.asks(verdict.ask);
    return { answer: "asked" };
};

/** What is taken of refusals read from anywhere: apps that are apps, and hosts an app may ask about (`mayBeAsked`), each as it was written. */
export const cleanApproved = (value: unknown, isApp: (name: string) => boolean): Approved | undefined => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
    return Object.fromEntries(
        Object.entries(value as Record<string, unknown>)
            .filter((entry): entry is [string, unknown[]] => isApp(entry[0]) && Array.isArray(entry[1]))
            .map(([app, domains]) => [app, [...new Set(domains.filter(mayBeAsked))].slice(0, MAX_HOSTS)] as const)
            .filter(([, domains]) => domains.length > 0)
            .slice(0, 64),
    );
};
