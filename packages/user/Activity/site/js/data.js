// THE DATA LAYER, ANSWERED BY THE SUPERVISOR. The page (app.js) asks the same calls as of data/mock.js (the
// preview's made-up rows); this file turns each into the supervisor's `signed` (the network's page library,
// `clientPlugin().signedLog`, `signedSpace` and `signedKeep`, asked through Home's frame). It holds no key, makes
// no frame and keeps nothing of the log.
//
// TWO THINGS ARE FETCHED BY THIS PAGE ITSELF, both from its own address and only once a transaction's own screen
// is open (`read`): the page's own reader of an action's arguments (js/arguments.js, the one built file of the
// site, too large to load with the list) and the schema a service publishes (`packages`: /schema?service=). THE
// NODE IS THEREBY TOLD which services' schemas this browser asked for, and when. Nothing of the log is sent with
// either.
//
// ONE THING IS KEPT BY THIS PAGE (issue 3176): each schema the node gave, with when, in this page's own storage at
// its own address (so for this network alone, and for whoever uses this browser). A schema rarely changes: one
// that is kept is not asked for again until it does not read an action, or the person asks for today's. So the
// node is told LESS of what is looked at here than it was.
//
// Activity has no service and no plugin of its own: the log is the supervisor's, in this browser, and the supervisor
// hands it only to an app the person gave leave (packages/user/Supervisor/ui/src/host/signed-reader.ts).
import { RPCError, account, clientPlugin, dock, getText, onlyInHome, proxyUrl } from "/common/common-lib.js";

const ways = window.ActivityWays;

// At its own address there is nothing to use: the tab goes to Home with Activity open (the library's `onlyInHome`).
const top = onlyInHome();
// (In Home the account is Home's: the library's account part tells the dock this page's height, route and title.)
if (!top) void account.ready;
const hello = top ? new Promise(() => {}) : dock.ready;
const started = hello.then((said) => ways.where(false, said));
const plugin = started.then((at) => (at.ask ? clientPlugin() : null));

/**
 * One reading. A refusal is thrown as what the page shows (`ways.refusal`). The first reading of all is put to the
 * person by Home, and waits for their answer: `query.onAsking` is called when it starts to wait.
 */
const read = async (query) => {
    const [at, p] = await Promise.all([started, plugin]);
    if (!p) throw Object.assign(new Error(at.sentence), { shown: { sentence: at.sentence } });
    try {
        return await p.signedLog(at.account, query);
    } catch (error) {
        const shown = ways.refusal(error && error.code, error && error.message);
        throw Object.assign(new Error(shown.sentence), { shown });
    }
};

/**
 * One call about what this device holds: the space, or a change of the two settings. A refusal is thrown as what
 * the page shows (`ways.keepRefusal`).
 */
const settings = async (call) => {
    const [at, p] = await Promise.all([started, plugin]);
    if (!p) throw Object.assign(new Error(at.sentence), { shown: { sentence: at.sentence } });
    try {
        return await call(p, at.account);
    } catch (error) {
        const shown = ways.keepRefusal(error && error.code, error && error.message);
        throw Object.assign(new Error(shown.sentence), { shown });
    }
};

/** The page's own reader, loaded once; one that could not be loaded is loaded again next time. */
const reader = (() => {
    let loading;
    return () =>
        (loading ||= import("./arguments.js").catch((error) => {
            loading = undefined;
            throw error;
        }));
})();
/** What this browser kept of `service`'s schema: `{ text, read }`, or null (none, or the storage is closed to this page). */
const keptOf = (service) => {
    try {
        return ways.keptSchema(localStorage.getItem(`schema:${service}`));
    } catch {
        return null;
    }
};
/** What `service` publishes, once for the page's life; one that could not be asked for is asked again next time. What the node gives is kept. */
const schemas = new Map();
/** Why today's schema could not be had, for a service the person asked it for. */
const notAsked = new Map();
const schemaOf = (service) => {
    if (!schemas.has(service))
        schemas.set(
            service,
            getText(proxyUrl("packages", `/schema?service=${encodeURIComponent(service)}`)).then(
                (text) => {
                    try {
                        localStorage.setItem(`schema:${service}`, ways.schemaToKeep(text, Date.now()));
                    } catch {
                        // (No room, or the storage is closed to this page: it is asked for again when the page is next opened.)
                    }
                    return { state: "published", text };
                },
                (error) => {
                    // ("Not found" is an answer: the service published none.)
                    if (error instanceof RPCError && error.status === 404) return { state: "none" };
                    schemas.delete(service);
                    return { state: "failed", why: String((error && error.message) || error) };
                },
            ),
        );
    return schemas.get(service);
};

/**
 * One action's arguments, by the page's reader (`made`) and the service's schema: the one the node gave while this
 * page is open, where it was asked; else the one this browser kept, where that reads the action; else the node is
 * asked. What `ActivityData.read` answers.
 */
const argumentsBy = async (made, service, method, data) => {
    const by = (schema) => {
        const said = made.readArgumentsJson(schema, method, data);
        return said.shown === true ? { read: true, json: said.json } : { read: false, why: said.why };
    };
    const kept = schemas.has(service) ? null : keptOf(service);
    if (kept) {
        const said = by({ state: "published", text: kept.text });
        if (said.read) return { ...said, kept: kept.read, ...(notAsked.has(service) ? { notAsked: notAsked.get(service) } : {}) };
    }
    return by(await schemaOf(service));
};

window.ActivityData = {
    /** Who the rows are of: the account Home is signed in as. */
    who: () => started.then((at) => (at.ask ? at.account : null)),
    /**
     * Rows, newest first: `{ rows, more }`. `before` (ms): only those sent earlier. `how.pressed`: this reading
     * follows the person's press on "Ask me again" (and ONLY then is it said: Home may then ask them once more).
     * `how.asking` is called if the reading has to wait for the person's answer to Home's question.
     */
    rows: (before, how) => read({ limit: 50, ...(before === undefined ? {} : { before }), ...(how && how.pressed === true ? { ask: true } : {}), ...(how && how.asking ? { onAsking: how.asking } : {}) }),
    /** One row with the bytes that were sent (hex), or null. */
    row: (at, name) => read({ at, name, whole: true }).then((said) => said.rows[0] || null),
    /**
     * WHAT ONE ACTION'S ARGUMENTS SAY, read against its service's schema: `{ read: true, json }` (one JSON object
     * as text) or `{ read: false, why }`. `data`: the arguments as hex, as the supervisor handed them on the one
     * row asked for. Never rejects.
     *
     * WHICH SCHEMA: the one the node gave while this page is open, where it was asked. Else the one this browser
     * kept, where that reads the action: the reading then says so (`kept`: when it was given, ms) and the node is
     * not asked. Else the node is asked, once for a service.
     */
    read: (service, method, data) => reader().then((made) => argumentsBy(made, service, method, data), (error) => ({ read: false, why: `The arguments could not be read: ${(error && error.message) || error}` })),
    /**
     * TODAY'S SCHEMA OF ONE SERVICE, FROM THE PERSON'S OWN PRESS beside a reading by a kept one: the node is asked
     * (once while the page is open) and what it gives is kept in place of the other. Resolves when that is done,
     * with nothing: `read` then says what there is to say, also where the node could not be asked. Never rejects.
     */
    today: (service) =>
        // (What was had says no `why`, and from then on the kept one is not read by: this is looked at only where it was not had.)
        schemaOf(service).then((schema) => void notAsked.set(service, schema.why)),
    /** What this device holds of the account's records, and the two settings that hold (the library's `SignedLogSpace`). */
    space: () => settings((p, account) => p.signedSpace(account)),
    /**
     * A change of the two settings, FROM THE PERSON'S OWN CHOICE on the screen that shows them: for how many days a
     * transaction is kept and how many bytes the records may use (0: no limit). One that lowers a limit is put to
     * the person by Home first: `how.asking` is called when it starts to wait. Resolves with the space as it then is.
     */
    keep: (next, how) => settings((p, account) => p.signedKeep(account, { keepDays: next.keepDays, quota: next.quota }, how && how.asking ? { onAsking: how.asking } : {})),
    /** How the dock says it runs ("web": a browser tab); undefined where it does not say. */
    level: () => hello.then(ways.levelOf),
    /** Has the dock show its own sheet of the ways to use the network. null: this dock has no such sheet. */
    improve: typeof dock.improve === "function" ? () => void dock.improve() : null,
};
window.dispatchEvent(new Event("activity-data"));
