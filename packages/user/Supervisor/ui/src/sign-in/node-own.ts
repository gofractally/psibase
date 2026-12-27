// THE NODE'S OWN SERVICES ARE NOT APPS AN ACCOUNT IS SIGNED IN TO (gofractally/psibase#3386).
//
// A name that begins `x-` is a service of the node itself (its event socket, its sign-up desk, its admin page). It is
// served at a host of this network as an app is, and an app's name may be written that way, but no account is entered
// into one. A sign-in page that took `app=x-events` for an app showed the person their accounts and, on one press,
// posted the account's session to that host, where the node set its cookie: the event socket, which a page of ANY app
// opens, then answered as that account.
//
// So a sign-in page refuses such a name, and says so. It is asked of the name the page's address gives
// (destination.ts `readDestination`), of the host that answered for that name after the node's redirects (any account
// may have the node redirect its own host to any other: destination.ts `resolveAppOrigin`, `nodeOwnAnswers`), and of
// what this tab kept of a round into an app (enter.ts `returnsTo`, last-step.ts). For such a name no account step is
// shown, no choice is recorded, no log-in is signed, and nothing is posted to its host.
//
// NOT REFUSED: a name that only has `x-` in it, or that begins with `x` and no hyphen: those are apps' names. And a
// request this page makes of a node's own service AS ITSELF (the sign-up desk's `/status`, the admin page's request
// for public keys) enters nobody, and stays.
//
// (Nothing is imported here: last-step.ts, which runs before anything else of the page, asks this file.)

/** Whether `name` is one of the node's own services, by its name. */
export const nodeOwn = (name: string): boolean => name.startsWith("x-");

/** Whether `address` is at the host of one of the node's own services. What is no address is at no host. */
export const atNodeOwn = (address: unknown): boolean => {
    if (typeof address !== "string") return false;
    try {
        return nodeOwn(new URL(address).host.split(".")[0]);
    } catch {
        return false;
    }
};

/**
 * Whether this tab's record of a round into an app (last-step.ts `HandOver`) is of a round into one of the node's own
 * services: by the name it has for the app, or by where its last step posts.
 */
export const forNodeOwn = (kept: { app?: unknown; action?: unknown }): boolean => (typeof kept.app === "string" && nodeOwn(kept.app)) || atNodeOwn(kept.action);

/**
 * THE NAME A SIGN-IN PAGE REFUSES, where it refuses one: the name its address gave (`refused`: destination.ts
 * `readDestination`), and the node is then asked nothing; or, for a name taken from the address as an app's, the
 * node's own service that ANSWERS for it (`answers`: destination.ts `nodeOwnAnswers`). The page names the host it
 * refuses: on the second road that is the answering one, which the person sees nowhere else. Nothing: an app's host
 * answers for the destination. (An address that names no app is the dock's, and the node is asked who answers for
 * the dock as for any name.)
 */
export const refusedName = async (destination: { app: string; explicit: boolean; refused?: string }, answers: (app: string) => Promise<string | undefined>): Promise<string | undefined> =>
    destination.refused ?? (destination.explicit ? await answers(destination.app) : undefined);

/** What the page says of such a name. `network`: this network's name, as the page shows it beside an app's. */
export const notAnAppWords = (name: string, network: string): string => `${name}.${network} is not an app your accounts can sign in to.`;
/** And its one press, which leads to the person's accounts with no app named. */
export const NOT_AN_APP_PRESS = "Your accounts";
