import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
// A VISITOR'S HOME ASKS NOTHING OF OTHER APPS.
//
// Home's page asks other apps through its own host (its content policy lets it ask nowhere else), and it does so
// FOR THE PERSON WHO IS SIGNED IN: the network's profile, a download. With nobody signed in there is nobody to
// ask for, and Home asks nothing: it shows its welcome, with the call to sign in, and frames an app's own page as
// it does for anybody. What a visitor sees of an app is that app's own page, asking its own host.
//
// THIS FILE IS THE ONE PLACE AN ADDRESS OF THAT KIND IS MADE. Every request of Home's for something of another app
// takes its address from `throughHome`, which has none for a visitor; and the test beside this file reads Home's
// sources and fails if such an address is written anywhere else. So "who is asked for" cannot be forgotten at one
// place: there is no address to ask at without saying who.

/** Who Home is open as: an account; `null`: nobody (a visitor); `undefined`: not known yet. */
export type Who = string | null | undefined;

// THE APPS WHOSE CLIENT PLUGINS THE DOCK ASKS BY NAME, as each app's own view (hooks-live.ts asks; `dockMayAsk`, below,
// says which apps the dock's own questions may go to). The dock's own is in carry.ts.
export const PROFILE_APP = "profiles";
export const KEY_ROOTS_APP = "key-roots";
export const HOSTS_APP = "hosts";
/** The role registry's app: the one whose client plugin the dock asks which accounts an account may act as. */
export const REGISTRY_APP = "roles";

/**
 * WHICH APPS' PLUGINS THE DOCK'S OWN QUESTIONS MAY GO TO, with what the dock's page knows of `app` (main.ts hands
 * it; the dock's carrier holds every question, channel and live query of the dock's own to it: carry.ts `asks`):
 * - `dock`: the dock itself, whose own plugin keeps its settings file.
 * - `onStack`: an auth service on the stack of roles in use, listened to for a change of members.
 * AND FOUR OF THE NETWORK'S OWN, each made by a package of the base: the Hosts registry (the question about a host
 * is put only after the registry is read), the key directory (the account's own panel), the role registry (the
 * Roles section) and profiles (where an account that is sent to is reached).
 * NO OTHER APP: which apps are on the account's Home lets none in, and no app is asked for what it is called.
 */
export const dockMayAsk = (app: string, known: { dock: boolean; onStack: boolean }): boolean =>
    known.dock || app === HOSTS_APP || app === KEY_ROOTS_APP || app === REGISTRY_APP || app === PROFILE_APP || known.onStack;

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
