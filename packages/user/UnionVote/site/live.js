// WHAT UNION VOTE'S PAGES READ: live queries of the app's client plugin, and nothing else.
//
// Each query (../queries/*.graphql) was prepared against the schema the plugin publishes when the site was built
// (`/queries.js`): at run time it is constant bytes handed to `clientPlugin().live`, and each answer's bytes are
// read with PSIO's run time (`/pql-runtime.js`). Nothing here asks the query service, nothing is compiled, and
// nothing is asked again because time passed or the window was shown: a watch is answered now, and again whenever
// the plugin says that what it selects changed.
//
// WHAT THE PLUGIN KEEPS CURRENT, AND WHAT IT DOES NOT. `followed` on an answer: true, the node tells the plugin
// of changes to what the answer holds (the reader's own unions and their members); false, the answer is as of the
// plugin's last read (every motion, and a union the reader is no member of). `check` has the plugin read again
// what it holds: a page says it once when it is opened and after the person sent something.
import { clientPlugin } from "/common/common-lib.js";
import { pqlQuery } from "/pql-runtime.js";
import * as prepared from "/queries.js";
import { itemOf, said } from "/read.js";

const made = new Map();
const query = (name) => {
    if (!made.has(name)) made.set(name, pqlQuery(prepared[name]));
    return made.get(name);
};

/**
 * Keeps the query `name` open with `variables`, through every session of the plugin (it is opened anew when the
 * account changes or the plugin is started again: what was said is void then). `onItem` is handed each answer
 * (`itemOf`). Returns the function that stops it.
 */
export const watch = (name, variables, onItem) => {
    const plugin = clientPlugin();
    const q = query(name);
    let stop;
    const open = () => {
        stop?.();
        stop = plugin.live(
            q.request(variables),
            (item) => onItem(itemOf((bytes) => q.read(bytes), item)),
            // (It is over: nothing arrives by itself any more.)
            (error) => onItem({ error: said(error ?? "It ended."), followed: false, ended: true }),
        );
    };
    open();
    const end = plugin.onSession(open);
    return () => (end(), stop?.());
};

/** Has the plugin read again what it holds. A refusal is not the page's to show: what is held stays on the screen. */
export const check = () => clientPlugin().call("check", {}).catch(() => undefined);
