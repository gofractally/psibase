// THE STORY: dummy answers to the hooks of roles-hooks.ts, in the mock's names (agents/app/roles-ui-mock). FOR THE UNIT
// TESTS ONLY: the dock itself asks the chain (roles-hooks.ts `roles`), and nothing of this file is in its pages.
import type { RoleKey } from "./roles-core";
import type { Action, Answer, AskPage, Handed, Level, MembersChanged, Role, RolesHooks } from "./roles-hooks";

// ---------------------------------------------------------------------
// THE DUMMY STORY (roles-ui-mock/mock/hooks2.js). The person is whoever is signed in: the story's "alice".

const NAMES: Record<string, string> = { "dockers-union": "Dockers Union", "acme-treasury": "Acme Treasury", payroll: "Payroll", "www.acme": "www.acme", family: "Family", "book-club": "Book Club", "psibase-news": "psibase-news" };
/** The story's two auth services: a shared account ("N of M approve"), and a union that votes by weight. */
const SHARED = "auth-roles";
const UNION = "union-vote";
const role = (account: string, level: Level, more: Partial<Role> = {}): Role => ({ account, authService: SHARED, level, public: false, owned: false, deeper: false, waiting: 0, ready: 0, ...more });
/** The roles of the person (any account that is not one of the story's roles), and of each role. */
const PERSON: Role[] = [role("acme-treasury", "approve", { deeper: true, waiting: 2 }), role("family", "propose"), role("book-club", "approve"), role("psibase-news", "view", { public: true }), role("dockers-union", "approve", { authService: UNION })];
const OF_ROLE: Record<string, Role[]> = {
    // (TWO DIFFERENTLY-RULED LAYERS: Acme Treasury is a shared account; the Dockers Union, where Acme Treasury holds a
    // seat, decides by a weighted vote, at another auth service. REACHABLE TWO WAYS: the person holds a seat of the
    // union too, and it is listed once for each way.)
    "acme-treasury": [role("payroll", "approve", { via: "acme-treasury", owned: true }), role("www.acme", "approve", { via: "acme-treasury", owned: true }), role("dockers-union", "approve", { via: "acme-treasury", authService: UNION })],
};
/** Each account's record, by the story: approvals needed, and who else can approve. An owned account is decided where its owner is. */
const RECORD: Record<string, { needed: number; others: string[]; level: Level; owned?: boolean }> = {
    "acme-treasury": { needed: 2, others: ["bob", "carol"], level: "approve" },
    payroll: { needed: 2, others: ["bob", "carol"], level: "approve", owned: true },
    "www.acme": { needed: 2, others: ["bob", "carol"], level: "approve", owned: true },
    family: { needed: 1, others: ["mom", "dad"], level: "propose" },
    "book-club": { needed: 1, others: ["erin", "frank"], level: "approve" },
    "psibase-news": { needed: 1, others: ["dan"], level: "view" },
    "dockers-union": { needed: 1, others: ["harbour-crew", "crane-ops"], level: "approve" },
};
/**
 * How each account's own auth service words its action, to the seat that sends it: its service, the method that
 * wraps, and its one sentence.
 */
const SAYS: Record<string, { service: string; method: string; sentence: (seat: string) => string }> = {
    "acme-treasury": { service: SHARED, method: "propose", sentence: (seat) => `Propose for Acme Treasury. ${seat}'s approval is the first of 2; bob or carol must approve too, then it is sent.` },
    payroll: { service: SHARED, method: "propose", sentence: () => "Send for Payroll. Payroll is owned by Acme Treasury: what Acme Treasury sends for it is sent at once." },
    "www.acme": { service: SHARED, method: "propose", sentence: () => "Send for www.acme. www.acme is owned by Acme Treasury: what Acme Treasury sends for it is sent at once." },
    family: { service: SHARED, method: "propose", sentence: () => "Propose for Family. mom or dad must approve; 1 approval is needed." },
    "book-club": { service: SHARED, method: "propose", sentence: () => "Send for Book Club. 1 approval is needed, and this is it: it is sent straight away." },
    "psibase-news": { service: SHARED, method: "propose", sentence: () => "Viewers cannot send for psibase-news." },
    "dockers-union": { service: UNION, method: "motion", sentence: (seat) => `Open a motion at the Dockers Union. ${NAMES[seat] ?? seat}'s seat casts 25 of 100 votes for it; it passes at 60, and is sent when it does.` },
};
/** What the story's two auth services pack as their action's argument: the account, and the actions it is to send. Theirs alone to read. */
interface Wrapped {
    account: string;
    actions: Action[];
}
const wrappedIn = (action: Action): Wrapped | undefined => ((action.service === SHARED || action.service === UNION) && action.data && typeof action.data === "object" ? (action.data as Wrapped) : undefined);
/** (The dummy's own hand, below: an account whose `wrap` names a page of a service that is NOT its own.) */
const wrongPage = new Map<string, string>();
/** (The dummy's own hand: an account whose set of keys takes more than the one the story's vault holds.) */
const needsKeys = new Map<string, number>();
/**
 * THE STORY'S KEYS, as a layer answers one (roles-core.ts `RoleKey`): the hash of a made-up checker's code, all 64
 * digits of one (the same sixteen, four times: no code has it), beside the key. Whose key it is is told by the
 * story's own key bytes (the letters `key-of-<account>`; `#2`: the account's second key), which only the story reads.
 */
const STORY_CHECKER = "5701e5c0de000001".repeat(4);
const KEY_OF = "key-of-";
const hexOf = (text: string): string => Array.from(new TextEncoder().encode(text), (byte) => byte.toString(16).padStart(2, "0")).join("");
const textOf = (hex: string): string => new TextDecoder().decode(Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16)));
export const storyKey = (account: string, second = false): RoleKey => ({ checker: STORY_CHECKER, data: hexOf(`${KEY_OF}${account}${second ? "#2" : ""}`) });

/**
 * THE STORY'S TWO ASK PAGES, drawn by hand into the frame the dock made (the story's services have no site). Each
 * says its own reading of what it was handed, asks the one thing only it needs, and answers its own action on
 * Continue. What a real service's page does at its own address.
 */
/** What the story's pages said, by the token each answered with: read back by `wrap` when it is asked again. */
const saidAnswers = new Map<string, Answer>();
let saidNo = 0;
const dummyPage = (frame: HTMLIFrameElement, page: AskPage, handed: Handed): Promise<{ said: string } | { refused: string }> =>
    new Promise((heard) => {
        const resolve = (answer: Answer) => {
            const said = `said-${++saidNo}`;
            saidAnswers.set(said, answer);
            heard({ said });
        };
        const union = page.service === UNION;
        const own = !SAYS[handed.account];
        const draw = () => {
            const doc = frame.contentDocument;
            const view = frame.contentWindow as (Window & typeof globalThis) | null;
            if (!doc || !view) return;
            const sheet = new view.CSSStyleSheet();
            sheet.replaceSync(
                "body{margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif;color:CanvasText;background:Canvas}h1{font-size:16px;margin:0 0 6px}p{margin:0 0 10px}ul{margin:0 0 12px;padding-left:18px}label{display:grid;gap:4px;margin:0 0 12px;font-size:12px}input{font:inherit;padding:6px 8px}button{font:inherit;padding:8px 14px;border-radius:8px;border:0;background:#2a6fdb;color:#fff}small{opacity:.7}:root{color-scheme:light dark}",
            );
            doc.adoptedStyleSheets = [sheet];
            const make = (tag: string, text: string, id?: string) => {
                const node = doc.createElement(tag);
                node.textContent = text;
                if (id) node.id = id;
                return node;
            };
            doc.body.dataset.service = page.service;
            doc.body.dataset.account = handed.account;
            // (What it was handed, for a walk to see: the whole of it, by each action's own service.)
            doc.body.dataset.whole = handed.whole.map((a) => a.service).join(",");
            const says = SAYS[handed.account];
            const list = doc.createElement("ul");
            list.id = "whole";
            // (Its reading of each action: another auth service's action by that service's own headline; an app's by the app.)
            for (const action of handed.whole) {
                const inside = wrappedIn(action);
                list.append(make("li", inside ? `${NAMES[inside.account] ?? inside.account}: ${SAYS[inside.account]?.sentence(action.sender) ?? ""}` : `What @${action.service} was asked to send (shown above, in its own words).`));
            }
            const field = doc.createElement("input");
            field.id = "note";
            field.value = union ? "Pay the printer" : "";
            const label = make("label", union ? "Motion title" : "Reason (optional)");
            label.append(field);
            const go = make("button", "Continue", "continue");
            // (A PERSON'S OWN SERVICE has nothing to wrap: it says what is signed, and answers it as it is.)
            if (own) {
                go.textContent = "Sign";
                // (Its account's keys: one passkey, 1 of 1. The dummy's hand, below, can make it a set the vault holds too few of.)
                const needed = needsKeys.get(handed.account) ?? 1;
                go.addEventListener("click", () => resolve({ keys: [storyKey(handed.account), ...(needed > 1 ? [storyKey(handed.account, true)] : [])], needed }));
                return doc.body.replaceChildren(make("small", `@${page.service}`), make("h1", `Sign as ${handed.account}`, "headline"), make("p", "One transaction, signed with your key.", "sentence"), list, go);
            }
            go.addEventListener("click", () => resolve({ parentActions: [{ sender: "", service: page.service, method: says?.method ?? "propose", data: { account: handed.account, actions: handed.whole } satisfies Wrapped }] }));
            doc.body.dataset.parent = handed.parent ?? "";
            doc.body.replaceChildren(make("small", union ? "Union Vote" : "Shared account"), make("h1", NAMES[handed.account] ?? handed.account, "headline"), make("p", says?.sentence(handed.parent ?? "") ?? "", "sentence"), list, label, go);
        };
        frame.addEventListener("load", draw, { once: true });
        frame.srcdoc = "<!doctype html><title>ask</title><body></body>";
    });
const isRole = (account: string) => account in NAMES;
/** The accounts the story has taken the person out of (`onMembersChanged`, fired by the dummy's own hand below). */
const removedFrom = new Set<string>();
const hearers = new Set<(change: MembersChanged) => void>();
let nextProposal = 54;
const proposed: { id: number; account: string; app: string; needed: number; have: number }[] = [];
/** The app whose action is innermost: the one the person was using. */
const targetOf = (action: Action): string => {
    const inside = wrappedIn(action);
    return inside?.actions[0] ? targetOf(inside.actions[0]) : action.service;
};

const ok = <T>(value: T): Promise<T> => Promise.resolve(structuredClone(value));

export const story: RolesHooks = {
    nameOf: (account) => NAMES[account] ?? account,
    rolesOf: (who) => ok((isRole(who) ? (OF_ROLE[who] ?? []) : PERSON).filter((r) => !removedFrom.has(r.account))),
    waitingCount: (_person, account) => ok(PERSON.find((r) => r.account === account)?.waiting ?? 0),
    // (An account of the story is not on the chain: the story says its service. Any other has none, answered so.)
    authServiceOf: async (account) => SAYS[account]?.service,
    // (No account of the story is one the producers speak for.)
    standingOf: async (account) => ({ there: !!SAYS[account], producers: false }),
    // (So the story's network starts an account with no app.)
    startingGrid: async () => [],
    // (THE STORY'S SERVICES, each deciding for itself: an account owned outright has nothing to ask and answers at
    // once; a shared account and the union ask on their own pages; a person's own service asks before it signs.)
    wrap: async (account, actions, _parent, said) => {
        // (Asked again with what its page said: the answer that page made.)
        const made = said === undefined ? undefined : saidAnswers.get(said);
        if (made) return { answer: made };
        const says = SAYS[account];
        if (says && RECORD[account]?.owned) return { answer: { parentActions: [{ sender: "", service: says.service, method: says.method, data: { account, actions } satisfies Wrapped }] } };
        const service = wrongPage.get(account) ?? says?.service ?? (await story.authServiceOf(account)) ?? "";
        return { page: { service, path: `/ask.html?account=${encodeURIComponent(account)}` } };
    },
    openPage: (frame, page, handed) => dummyPage(frame, page, handed),
    pageTold: (frame, short) => {
        const doc = frame.contentDocument;
        if (!doc) return;
        const why = doc.getElementById("why") ?? doc.body.appendChild(doc.createElement("p"));
        why.id = "why";
        why.textContent = `Nothing was sent: this takes ${short.needed} of the account's keys, and this device holds ${short.held}.`;
    },
    // (The story's vault holds the one key of whoever is signed in: any account that is not one of the story's.)
    vaultHolds: (keys) =>
        ok(
            keys.filter((key) => {
                const of = textOf(key.data);
                return of.startsWith(KEY_OF) && !SAYS[of.slice(KEY_OF.length)] && !of.endsWith("#2");
            }),
        ),
    sign: (_person, actions, _keys) => {
        // (Each layer's own record of what now waits at it; the number answered is the account in use's.)
        let id = 0;
        const record = (action: Action): void => {
            const inside = wrappedIn(action);
            if (!inside) return;
            const rec = RECORD[inside.account] ?? { needed: 1, others: [], level: "none" as Level };
            id = nextProposal++;
            proposed.push({ id, account: inside.account, app: targetOf(action), needed: rec.needed, have: rec.level === "approve" && rec.needed > 1 ? 1 : 0 });
            inside.actions.forEach(record);
        };
        actions.forEach(record);
        return ok({ id });
    },
    // (The story's services keep what they are handed waiting, except an owned account's: its owner's send is its own.)
    workingState: (account) => Promise.resolve(RECORD[account] ? (RECORD[account].owned ? "none" : "deciding") : undefined),
    workingOn: (account, _action) => {
        const waits = proposed.find((p) => p.account === account);
        if (!waits) return ok(undefined);
        const union = SAYS[account]?.service === UNION;
        return ok({ state: "waiting" as const, line: union ? "Vote open: 25 of 100 cast, 60 pass" : `${waits.have} of ${waits.needed} approved`, link: { app: SAYS[account]?.service ?? SHARED, path: `/?proposal=${waits.id}` } });
    },
    sentAndWaiting: (account, app) =>
        ok(
            proposed
                .filter((p) => p.account === account && p.app === app)
                .map((p) => ({ id: p.id, account: p.account, title: `Sent as ${NAMES[p.account] ?? p.account}`, progress: `${p.have} of ${p.needed} approved`, link: { app: SAYS[p.account]?.service ?? SHARED, path: `/?proposal=${p.id}` } })),
        ),
    onMembersChanged: (heard) => {
        hearers.add(heard);
        return () => void hearers.delete(heard);
    },
};

/**
 * THE DUMMY'S OWN HAND, for a walk and a demonstration: the story takes `who` out of `account`, and everybody who
 * listens is told, as the account service's event will tell them. Not part of `RolesHooks`: the real module has none.
 */
export const dummyRemoves = (account: string, who: string): void => {
    removedFrom.add(account);
    for (const heard of [...hearers]) heard({ account, added: [], removed: [who], changed: [] });
};
/** The dummy's own hand, for the walk's planted fault: `account`'s `wrap` names a page of `service`, which is not its own (undefined: its own again). */
export const dummyWrongPage = (account: string, service: string | undefined): void => {
    if (service) wrongPage.set(account, service);
    else wrongPage.delete(account);
};
/** The dummy's own hand: `account`'s own service answers a set that takes `needed` of its keys; the story's vault holds one. */
export const dummyNeedsKeys = (account: string, needed: number): void => void needsKeys.set(account, needed);
