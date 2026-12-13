// EVERY STUB OF HOME'S SETTINGS, IN ONE FILE. A stub has the signature the screens were approved with (src/data/api.ts,
// where each shape is written out) and answers NOTHING: it rejects with `NotYet`, and the screen then says "Not
// available yet" and draws no figure. A stub never answers made-up data; that stays in the review (src/data/dummy.ts).
// To make one real: answer it in real.ts (or a file beside it), take its name out of here; the type below then
// refuses a hook that is in both or in neither.
//
// stub                               stands in for                                              who builds it            shape agreed (api.ts)
// ---------------------------------  ---------------------------------------------------------  -----------------------  ------------------------------------------------
// activity, activityEntry,           the log of every transaction this device signed            the supervisor           activity(after_id, first <= 100, app?) -> ActivityRow[];
//   clearActivity, onActivity          (and `held` of activityKeeping, null in real.ts)           (psibase-ea)             activityEntry(id) -> ActivityEntry | null (ActionRecord: sender, service, method, args, args_sha256, args_len, described_by { service, plugin, plugin_plain }, described, described_state, shown_before)
// describe, readArgs                 a service's plugin describing its action (HTML and CSS);   the supervisor           describe(service, method, args) -> { by, html } | null;
//                                      the kept arguments read with the schema of now             (psibase-ea)             readArgs(service, method, args hex) -> pjson text | null
// limitsEnforced (answers false),    counting what each app used and holding it to its limit;   the supervisor           spend: { all: { budget, per }, ask_above, default: { budget, per, rate? }, apps: { <app>: { budget, per, rate?, ask? } } }
//   estimate, pending, answer,         the first-approval sheet and "ask again"                   (psibase-ea)             (the setting itself is REAL: real.ts); Spend.spent / SpendAll.spent: Psi | null, Pending { id, app, name, tx, reason }
//   onTransaction, fuel                (and `spent`, `periodEnds` of spend/spends/spendAll, null in real.ts)
// outsideList, outsideRemove         the user's list of hosts outside the network               the supervisor           dock actions on `dock/<app>`: outside-list { id } -> { id, ok: true, lines: [{ app, via, host, at }] };
//                                      (Settings > Connections, "May contact these hosts")        (psibase-ea; on head     outside-remove { id, app, via, host }; refused: { id, ok: false, why }. (outside-add is the supervisor's own question.)
//                                                                                                 at f0f6b8eef7)
// staged, stagedOne, answerStaged    staged transactions that wait for the person's answer      the StagedTx query       Staged { id, txid, propose_block, propose_date_ms, proposer, auto_exec, actions, needed, accepted, rejected, enough (bool), state (open | executed | rejected | expired) }
// publishedKeys, removeKey,          the keys the account published in each app                 claude/app-keys          KeyRow { app, state: published | removed | other }
//   publishAgain                                                                                  (Home `keyRowsList`)
// relays, setRelays, addRelay,       the person's own STUN and TURN servers, the host's relay   claude/chat              Relays { servers: [{ url, username, credential, on }], first: host | own, relayOnly }; HostRelay; TestVerdict
//   tests, testRelay                   (Settings > Connections)                                   (Home `connectionsPanel`)
// signIn, storeApps, install         the dock's own sign-in and the App Store's pages:          nobody: main.ts and      (used by the review's arriving pages only; no Settings screen calls them)
//                                      not part of Settings                                       the App Store do them
//
// (x-files: the quota and the used amount of an account's files are not shown in Settings; the QUOTA BAR under the app
// in front, quota.ts, is the fuel limit's, and draws nothing until `spent` is counted.)
import type { Data } from "../data/api";
import type { RealHooks } from "./real";

/** What a stub rejects with. A screen tells it from a failure by its name (dom.ts `notYet`). */
export class NotYet extends Error {
    constructor(what: string) {
        super(`Not available yet: ${what}.`);
        this.name = "NotYet";
    }
}
const notYet =
    (what: string) =>
    (): Promise<never> =>
        Promise.reject(new NotYet(what));
/** A stub that listens: nothing is ever told, and the way to stop listening does nothing. */
const never = () => () => undefined;

export const stubs: Omit<Data, keyof RealHooks> = {
    activity: notYet("the list of what this device signed"),
    activityEntry: notYet("the list of what this device signed"),
    clearActivity: notYet("the list of what this device signed"),
    onActivity: never,
    describe: notYet("a service's description of its action"),
    readArgs: notYet("reading an action's arguments"),
    limitsEnforced: () => Promise.resolve(false),
    estimate: notYet("estimating a transaction"),
    pending: notYet("asking about a transaction"),
    answer: notYet("asking about a transaction"),
    onTransaction: never,
    fuel: notYet("the account's fuel through this hook"),
    outsideList: notYet("the list of hosts outside this network"),
    outsideRemove: notYet("the list of hosts outside this network"),
    staged: notYet("staged transactions"),
    stagedOne: notYet("staged transactions"),
    answerStaged: notYet("staged transactions"),
    publishedKeys: notYet("published keys"),
    removeKey: notYet("published keys"),
    publishAgain: notYet("published keys"),
    relays: notYet("connections"),
    setRelays: notYet("connections"),
    addRelay: notYet("connections"),
    tests: notYet("connections"),
    testRelay: notYet("connections"),
    signIn: notYet("signing in through this hook"),
    storeApps: notYet("the App Store's list through this hook"),
    install: notYet("installing through this hook"),
};
