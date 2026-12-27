import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// A VISITOR'S HOME ASKS NOTHING OF OTHER APPS.
//
// Home's page asks other apps through its own host (its content policy lets it ask nowhere else), and it does so
// FOR THE PERSON WHO IS SIGNED IN: their apps, the pictures of those, the network's profile, a download. With
// nobody signed in there is nobody to ask for, and Home asks nothing: it shows its welcome, with the call to sign
// up or sign in, and frames an app's own page as it does for anybody. What a visitor sees of an app (the store's
// list and its pictures, say) is that app's own page, asking its own host.
//
// THIS FILE IS THE ONE PLACE AN ADDRESS OF THAT KIND IS MADE. Every request of Home's for something of another app
// takes its address from `throughHome`, which has none for a visitor; and the test beside this file reads Home's
// sources and fails if such an address is written anywhere else. So "who is asked for" cannot be forgotten at one
// place: there is no address to ask at without saying who.

/** Who Home is open as: an account; `null`: nobody (a visitor); `undefined`: not known yet. */
export type Who = string | null | undefined;

// THE APPS WHOSE CLIENT PLUGINS THE DOCK ASKS BY NAME, as each app's own view (hooks-live.ts asks; `dockMayAsk`, below,
// says which apps the dock's own questions may go to). The store's is in store.ts (`STORE_APP`); the dock's own in carry.ts.
/** The app whose plugin says the account's fuel, and where "get resources" is (the Supervisor's `FUEL_APP`). */
export const FUEL_APP = "vserver";
/** The app whose plugin says a balance (the Supervisor's `WALLET_APP`). */
export const WALLET_APP = "tokens";
export const CONTACTS_APP = "contacts";
export const PROFILE_APP = "profiles";
export const KEY_ROOTS_APP = "key-roots";
export const HOSTS_APP = "hosts";
/** The role registry's app: the one whose client plugin the dock asks which accounts an account may act as. */
export const REGISTRY_APP = "roles";

/**
 * WHICH APPS' PLUGINS THE DOCK'S OWN QUESTIONS MAY GO TO, with what the dock's page knows of `app` (main.ts hands
 * it; the dock's carrier holds every question, channel and live query of the dock's own to it: carry.ts `asks`):
 * - `listed`: an app the store lists (the fuel, the balance, the store itself).
 * - `dock`: the dock itself, whose own plugin keeps its settings file.
 * - `onStack`: an auth service on the stack of roles in use, listened to for a change of members.
 * AND FOUR OF THE NETWORK'S OWN, LISTED IN THE STORE OR NOT, each made by a package of the base: the Hosts registry
 * (the question about a host is put only after the registry is read, and a network whose store does not list Hosts
 * must not thereby answer every such question "not registered"), the key directory (the account's own panel), the
 * role registry (the Roles section) and profiles (where an account that is sent to is reached).
 * NO OTHER APP BY ITS NAME: an app the store does not list is not asked, whatever it is called.
 */
export const dockMayAsk = (app: string, known: { listed: boolean; dock: boolean; onStack: boolean }): boolean =>
    known.listed || known.dock || app === HOSTS_APP || app === KEY_ROOTS_APP || app === REGISTRY_APP || app === PROFILE_APP || known.onStack;

/** Whether Home may ask anything of another app: only for an account that is signed in. Not for a visitor, and not before it is known. */
export const mayAskApps = (who: Who): who is string => typeof who === "string" && who.length > 0;

const NAME = accountNamePattern;
const APP = appNamePattern;
const DOOR = "/proxy/";

/**
 * THE ADDRESS, AT HOME'S OWN HOST, OF `path` OF `app`, to ask at for `who`. Undefined for a visitor, while who is
 * signed in is not known, and for what is not an app's name or a path: there is then nothing to ask.
 */
export const throughHome = (who: Who, app: string, path: string): string | undefined => (mayAskApps(who) && APP.test(app) && path.startsWith("/") ? `${DOOR}${app}${path}` : undefined);

/** Whether `address` is one `throughHome` makes for `path…` of `app` (a copy kept on the device is held to it before it is used). */
export const isThroughHome = (address: unknown, app: string, path: string): address is string => typeof address === "string" && APP.test(app) && path.startsWith("/") && address.startsWith(`${DOOR}${app}${path}`);

/** The rest of such an address: the app's own path. */
export const pathThroughHome = (address: string, app: string): string => address.slice(`${DOOR}${app}`.length);

/**
 * WHO THE NODE SAYS THIS HOST'S SESSION IS FOR, from its answer at Home's own `/common/whoami` (a page of Home's
 * that is not the dock asks it itself). An account; `null`: nobody; `undefined`: the answer does not say.
 */
export const whoOf = (answer: unknown): Who => {
    if (typeof answer !== "object" || answer === null) return undefined;
    const said = (answer as { account?: unknown }).account;
    if (said === null || said === "") return null;
    return typeof said === "string" && NAME.test(said) ? said : undefined;
};
