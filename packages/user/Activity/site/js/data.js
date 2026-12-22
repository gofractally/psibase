// THE DATA LAYER, ANSWERED BY THE SUPERVISOR. The page (app.js) asks the same calls as of data/mock.js (the
// preview's made-up rows); this file turns each into the supervisor's `signed` (the network's page library,
// `clientPlugin().signedLog`, `signedSpace` and `signedKeep`, asked through Home's frame). It holds no key, makes
// no frame and keeps nothing.
//
// TWO THINGS ARE FETCHED BY THIS PAGE ITSELF, both from its own address and only once a transaction's own screen
// is open (`read`): the page's own reader of an action's arguments (js/arguments.js, the one built file of the
// site, too large to load with the list) and, once for each service, the schema that service publishes
// (`packages`: /schema?service=). THE NODE IS THEREBY TOLD which services' schemas this browser asked for, and
// when. Nothing of the log is sent with either.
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
/** What `service` publishes, once for the page's life; one that could not be asked for is asked again next time. */
const schemas = new Map();
const schemaOf = (service) => {
    if (!schemas.has(service))
        schemas.set(
            service,
            getText(proxyUrl("packages", `/schema?service=${encodeURIComponent(service)}`)).then(
                (text) => ({ state: "published", text }),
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
     * WHAT ONE ACTION'S ARGUMENTS SAY, read against the schema its service publishes now: `{ read: true, json }`
     * (one JSON object as text) or `{ read: false, why }`. `data`: the arguments as hex, as the supervisor handed
     * them on the one row asked for. Never rejects.
     */
    read: (service, method, data) =>
        Promise.all([reader(), schemaOf(service)]).then(
            ([made, schema]) => {
                const said = made.readArgumentsJson(schema, method, data);
                return said.shown === true ? { read: true, json: said.json } : { read: false, why: said.why };
            },
            (error) => ({ read: false, why: `The arguments could not be read: ${(error && error.message) || error}` }),
        ),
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
