// WHAT THE SUPERVISOR'S FRAME HANDED THE DOCK OF A SEND IN A ROLE, READ STRICTLY (`ROLES_SUBMIT`; who may ask it and
// what is answered before the stack is read: submit-asked.ts). main.ts goes on from what this reads: the unwinding.
//
// A SEND STANDS IN ONE OF TWO PLACES (Supervisor ui/src/host/roles-submit.ts `submitInRole`):
//
//   `actions`   AN APP'S OWN SEND: each action { service, method, data }. Where the frame knows whose plugin added an
//               action it says so (`by`), and here that is the app itself: an action said to be another app's does
//               not come this way. A LEGACY PAGE'S FRAME says no `by`: there an action's service IS the plugin that
//               added it, so an action of another service than the app's was added by that service's plugin.
//   `joined`    A SEND OTHER APPS' PLUGINS ADDED TO: { actions, apps }. Each action says whose plugin added it (`by`);
//               `apps` lists the apps other than the sender that added, each with how it said the person allowed its
//               action (`how`: kept for the record; the dock shows it nowhere and decides nothing by it).
//
// THE DOCK STANDS BEHIND A LIST ONLY IF IT FITS: every app on it added an action; every action is the sending app's
// or a listed app's; no app is on it twice, the sending app never; AND NO APP ON IT IS THE SIGN-IN SERVICE OF AN
// ACCOUNT ON THE STACK, by the chain's word (`auth`) and whatever the service is called: a layer's own service acts
// for the rung below it and is not an app that adds to a send made as that account.
//
// What is read: the actions as the unwinding takes them, each action another app's plugin added marked with that app
// (`Action.added`): the dock's sheet is then always due and says who added which (roles-core.ts `mustApprove`,
// `approvalOf`). ANYTHING ELSE IS NOT READ, whole: nothing is unwound, and the frame is answered `NOT_READ`.
import type { Action } from "./roles-hooks";

/** What a send that cannot be read is answered with. Nothing is unwound for it. */
export const NOT_READ = "the send could not be read";

/** What the dock knows when it reads a send: who is signed in, the account this app's send is unwound from, and the chain's word of the stack's sign-in services (`auth[0]` the person's own). */
export type ReadAt = { who: string; sender: string; isApp(name: unknown): name is string; auth: readonly string[] };
/** `apps`: the apps that added, each with how it said the person allowed it; none for a send nobody is listed for. */
export type SendRead = { actions: Action[]; apps: { service: string; how: string }[] };

export const sendRead = (m: { app: string; user?: unknown; as?: unknown; actions?: unknown; joined?: unknown }, at: ReadAt): SendRead | undefined => {
    // (`user`: said by the frame that knows it, the dock's own; a legacy page's frame says none. `as`: the account the
    // plugin was told, which must be the rung the dock unwinds from.)
    if ((m.user !== undefined && m.user !== at.who) || (m.as !== undefined && m.as !== at.sender)) return undefined;
    const listed = m.joined !== undefined;
    const from = (listed ? m.joined : m) as { actions?: unknown; apps?: unknown } | null;
    // (One place, never both.)
    if (!from || (listed && m.actions !== undefined) || !Array.isArray(from.actions) || !from.actions.length) return undefined;
    const apps: SendRead["apps"] = [];
    if (listed) {
        if (!Array.isArray(from.apps) || !from.apps.length) return undefined;
        for (const one of from.apps as { service?: unknown; how?: unknown }[]) {
            const service: unknown = one?.service;
            if (!at.isApp(service) || typeof one.how !== "string") return undefined;
            // (Never the sign-in service of an account on the stack, by the chain's word; and nobody twice.)
            if (at.auth.includes(service) || apps.some((had) => had.service === service)) return undefined;
            apps.push({ service, how: one.how });
        }
    }
    const actions: Action[] = [];
    /** The apps other than the sender whose plugins added an action. */
    const adders = new Set<string>();
    for (const a of from.actions as { service?: unknown; method?: unknown; data?: unknown; by?: unknown }[]) {
        const service: unknown = a?.service;
        if (!at.isApp(service) || typeof a.method !== "string" || typeof a.data !== "string") return undefined;
        // WHOSE PLUGIN ADDED IT: as the frame says. Where it says nothing (a legacy page's frame; never in a listed
        // send), the action's own service. Another app's, said by the frame: only one that is on the list.
        const said: unknown = a.by;
        if (said === undefined ? listed : !at.isApp(said) || (said !== m.app && !apps.some((app) => app.service === said))) return undefined;
        const by = at.isApp(said) ? said : service;
        if (by !== m.app) adders.add(by);
        actions.push({ sender: at.sender, service, method: a.method, data: a.data, ...(by === m.app ? {} : { added: by }) });
    }
    // (Every app on the list added an action. The sender's own actions are nobody's addition, so the sender is never on it.)
    if (apps.some((app) => !adders.has(app.service))) return undefined;
    return { actions, apps };
};
