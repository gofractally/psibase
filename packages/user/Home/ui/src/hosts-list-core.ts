// HOME · A LIST OF SERVERS AN APP WANTS TO CONTACT, ASKED ONCE (the rule for one host: hosts-core.ts). An app names
// no outside host in its own policy: every outside request goes through its plugin's `host::outside` and the
// person's list at the supervisor. An app that needs several servers at once (a wallet's first use) would otherwise
// put as many questions in a row. So the question can be asked ONCE FOR A LIST (`dock.hosts.allowList`), on a sheet of
// the dock's own with a row and a tick for each host (hosts-list.tsx), and EACH HOST IS KEPT AND TAKEN BACK ON ITS
// OWN, as a line of the supervisor's list: written allowed for each host that was ticked, and written refused
// ("Don't allow") for each that was not.
//
// ONE RULE WITH THE QUESTION ABOUT ONE HOST. Which hosts may be asked about (`mayBeAsked`), the guards (`allowStep`:
// only the app in front, one question at a time, only after a press, never again after "Don't allow", the hold after
// an answer), what the Hosts registry's answer makes of a host (`hostVerdict`), the line "Allow" writes (`lineHost`)
// and the moment the answers take no press (`questionStep`) are that file's, used here for each host of the list.
// What is the list's own: its form (`listOf`), one look-up for all of it, and what an answer keeps (`listKept`).
//
// Nothing here touches the page.
import { type HostDeps, type HostQuestion, allowStep, hasHostForm, hasLine, hostVerdict, lineHost, mayBeAsked, nameOf, pressCounts, questionStep, readsOwnHosts, refusedLine } from "./hosts-core";

/** The most hosts one list names. */
export const MAX_LIST = 8;

/**
 * THE LIST AN APP HANDED IN, as the hosts it names in the order it named them. UNDEFINED WHERE IT IS NOT ONE THE DOCK
 * TAKES, and then the call fails and nobody is asked: not a list; none, or more than `MAX_LIST`; a host named twice;
 * or anything that has not the form of a host (`hasHostForm`: not a text, upper case, a path, a single label).
 * (A host that has the form and may never be asked about is another matter: the list is taken, and that host is
 * answered no with no row, `hostListLookUp`.)
 */
export const listOf = (domains: unknown): string[] | undefined => {
    if (!Array.isArray(domains) || domains.length < 1 || domains.length > MAX_LIST) return undefined;
    if (!domains.every(hasHostForm) || new Set(domains).size !== domains.length) return undefined;
    return [...domains];
};

/**
 * THE QUESTION ABOUT A LIST: `hosts`, as the app named them, in its order; `before`, for each of them the answer that
 * needs nobody (true: it has its line already; false: it may never be asked about, or the person said "Don't allow"
 * before, or the registry's answer refuses it), undefined for a host that is put to the person; and `rows`, those
 * hosts in the same order, each as the question about one host would have it (its kind, the host as asked, and who
 * the registry says registered its name).
 */
export type ListQuestion = { hosts: string[]; before: (boolean | undefined)[]; rows: HostQuestion[] };
/** What the look-up needs of the dock: what the look-up for one host needs, and the way to put the list's question. */
export type ListDeps = Omit<HostDeps, "asks"> & { asks(question: ListQuestion): void };
/**
 * What a look-up came to. `answered`: nobody is asked, and each host's answer stands, in the order asked. `asked`: the
 * sheet is up. `failed`: the registry, or the supervisor's list, could not be read. `silent`: the account changed
 * while the supervisor's list was read, and the app is told nothing.
 */
export type ListOutcome = { answer: "answered"; allowed: boolean[] } | { answer: "asked" | "failed" | "silent" };

/**
 * FROM AN APP'S "may I contact these hosts" TO THE SHEET (main.ts `askHostList`), as `hostLookUp` goes for one host.
 *   1. The supervisor's list: a host that has its line is allowed, with no press and whichever app is in front.
 *   2. For each other host, the guards of the question about one (`allowStep`): a host that may never be asked about
 *      and one the person refused before (its line is there, refused) are answered no; the rest wait for the registry
 *      only where the app asked for a question, is the app in front, no other question is up and the person's press
 *      counts (not in the hold after an answer). THE GUARDS HOLD FOR THE LIST AS A WHOLE: what stops one host that
 *      needs the person stops them all. A LIST THE SUPERVISOR DID NOT GIVE allows nothing, and nobody is asked by
 *      it (whether the person said "Don't allow" is not known): where the sheet would have come, the list fails.
 *   3. THE REGISTRY, ONCE FOR THE LIST: each NAME is read once, however many of the hosts have it (two ports of one
 *      name), one after the other, and the account's own list of hosts once at most. (The Hosts plugin's `claimants`
 *      takes one domain, answered from the registry's index by domain: one such read for each name, eight at most.)
 *      A REGISTRY THAT CANNOT BE READ FAILS THE WHOLE LIST: nobody is asked about a part of it.
 *   4. As things are THEN (the same account, the same app in front, no other question up), `hostVerdict` for each
 *      host. Those it asks about are the sheet's rows. NO ROW: NO SHEET, and the answers stand as they are.
 */
export const hostListLookUp = async (asked: { app: string; hosts: string[]; ask: boolean; pressed: boolean; at: number; as: string }, deps: ListDeps): Promise<ListOutcome> => {
    const lines = await deps.lines(asked.app);
    const before = deps.now();
    if (before.who !== asked.as) return { answer: "silent" };
    const pressed = pressCounts(asked.pressed, before.answered, asked.at);
    const steps = asked.hosts.map((host) =>
        !mayBeAsked(host) ? "never" : allowStep({ allowed: !!lines && hasLine(lines, asked.app, host), refused: !!lines && refusedLine(lines, asked.app, host), ask: asked.ask, inFront: asked.app === before.front, busy: before.asking || before.looking, pressed }),
    );
    const known: (boolean | undefined)[] = steps.map((step) => (step === "allowed" ? true : step === "look-up" ? undefined : false));
    const stands = (): ListOutcome => ({ answer: "answered", allowed: known.map((yes) => yes === true) });
    const open = asked.hosts.filter((_, n) => steps[n] === "look-up");
    if (!open.length) return stands();
    if (!lines) return { answer: "failed" };
    deps.looking(true);
    const registered = new Map<string, string[] | undefined>();
    let read = true;
    for (const name of new Set(open.map(nameOf))) {
        registered.set(name, await deps.claimants(name).catch(() => undefined));
        // (One that could not be read fails the list, `hostVerdict`: the rest is not asked for.)
        if (!registered.get(name)) {
            read = false;
            break;
        }
    }
    const mine = read && open.some((host) => readsOwnHosts(host, registered.get(nameOf(host)))) ? await deps.myHosts().catch(() => undefined) : [];
    deps.looking(false);
    const after = deps.now();
    if (after.who !== asked.as || after.front !== asked.app || after.asking) return stands();
    const verdicts = new Map(open.map((host) => [host, hostVerdict(host, deps.where, { registered: registered.get(nameOf(host)), mine })] as const));
    if ([...verdicts.values()].some((verdict) => "failed" in verdict)) return { answer: "failed" };
    const rows: HostQuestion[] = [];
    asked.hosts.forEach((host, n) => {
        const verdict = verdicts.get(host);
        if (!verdict) return;
        if ("ask" in verdict) rows.push(verdict.ask);
        else known[n] = false;
    });
    if (!rows.length) return stands();
    deps.asks({ hosts: asked.hosts, before: known, rows });
    return { answer: "asked" };
};

/**
 * WHAT THE PERSON DID WITH THE SHEET: "Allow", with the hosts whose rows were ticked then; "Don't allow"; or closed it
 * (Escape, its ×).
 */
export type ListSaid = { allow: string[] } | "deny" | "close";
/**
 * WHAT AN ANSWER KEEPS, row by row. "ALLOW": the line of every ticked host is written, each its own (`write`), and
 * the line of every host that was NOT ticked is written REFUSED, "Don't allow" for exactly that host (`refuse`).
 * "DON'T ALLOW": every row's line is written refused. CLOSED: NOTHING IS KEPT, of any row.
 */
export const listKept = (question: ListQuestion, said: ListSaid): { write: HostQuestion[]; refuse: HostQuestion[] } => {
    if (said === "close") return { write: [], refuse: [] };
    const ticked = new Set(said === "deny" ? [] : said.allow);
    return { write: question.rows.filter((row) => ticked.has(row.host)), refuse: question.rows.filter((row) => !ticked.has(row.host)) };
};

/** THE ANSWERS WHERE NOBODY ANSWERED (the question went with its account, or with its app): every row is a no, and nothing is kept. */
export const listUnanswered = (question: ListQuestion): boolean[] => question.before.map((yes) => yes === true);

/** What keeping an answer needs of the dock: the two answers go to ONE place, the supervisor's list. Neither rejects. */
export type ListKeeps = {
    /** The supervisor writes ONE line ALLOWED, for this host (`lineHost` of a row); whether it said that it did. */
    add(host: string): Promise<boolean>;
    /** The supervisor writes ONE line REFUSED ("Don't allow"), for this host (`lineHost` of a row); whether it said that it did. */
    refuse(host: string): Promise<boolean>;
};
/**
 * AN ANSWER IS KEPT, and the app's answer comes of it: ONE ANSWER FOR EACH HOST, IN THE ORDER ASKED. A host that
 * needed nobody keeps the answer it had (`before`); a row is allowed where its line was written, and only there.
 * The lines are written one after the other, the refused ones first (the supervisor takes one host in a message, and
 * one at a time). A refusal that could not be written changes no answer: its row was not ticked, and is a no.
 */
export const hostListSettle = async (question: ListQuestion, said: ListSaid, deps: ListKeeps): Promise<boolean[]> => {
    const { write, refuse } = listKept(question, said);
    for (const row of refuse) await deps.refuse(lineHost(row));
    const wrote = new Map<string, boolean>();
    for (const row of write) wrote.set(row.host, await deps.add(lineHost(row)));
    return question.hosts.map((host, n) => question.before[n] ?? wrote.get(host) === true);
};

/** The question that is up: the list, the app that asked and its number for the ask, when the sheet appeared, and for which account. */
export type ListUp = ListQuestion & { app: string; id: number; since: number; as: string };
/**
 * A PRESS ON THE SHEET (main.ts `answerHostList`). Undefined: nothing happens, and the sheet stays (none is up; its
 * answers are still held, `questionStep`; or "Allow" with no row ticked, which the sheet draws as off). Otherwise the
 * sheet goes (`down`, said before anything is kept: the hold after an answer starts there) and the app's answers come:
 *   - CLOSED, at any moment: nothing is kept, and every row is answered no;
 *   - a press for another account than the one asked: the same (nobody refused, nobody allowed);
 *   - "Allow" or "Don't allow", once the answers take a press: kept row by row (`hostListSettle`).
 */
export const hostListPress = (up: ListUp | undefined, said: ListSaid, at: { who: string | undefined; now: number; holdMs: number }, deps: ListKeeps & { down(): void }): Promise<boolean[]> | undefined => {
    if (!up) return undefined;
    const step = said === "close" ? "go" : questionStep(up, { press: true, who: at.who, now: at.now, holdMs: at.holdMs });
    if (step === "keep") return undefined;
    if (step === "answer" && said !== "close" && said !== "deny" && !listKept(up, said).write.length) return undefined;
    deps.down();
    return hostListSettle(up, step === "go" ? "close" : said, deps);
};
