// Which apps may use the live feed of a user's installed apps (the feed,
// and listing, installing and removing apps). See home-page.ts for the
// whole.
//
// RULES enforced here:
//   - The home page has access by default. Any other app has it only if
//     the USER said yes, and loses it when the home page revokes it.
//   - Who is asking is `turn.caller`: the supervisor's reading of the
//     page's origin. No message field takes part.
//   - The check is made in EVERY turn with the plugins (`granted`), so a
//     grant that is taken away ends a feed that is running.
//   - The user is asked by the permission prompt that plugins already use
//     (`turn.askUser`: permissions:plugin, shown on the supervisor's own
//     prompt page, which the asking page cannot draw over or imitate).
//     Nothing here grants by itself: an app is added to the list only
//     after that plugin says the user approved.
//   - The list is the supervisor's own (this origin's localStorage), one
//     per signed-in user.
//   - This is access to the FEED. What an installed app discloses is still
//     decided by that app's plugin, asked as the calling page: a granted
//     page an app does not trust gets that app as `failed: not allowed`.
import { type AsPage, HOME_PAGE_APP, type PageTurn } from "./home-page";

const STORAGE_KEY = "psibase.live-apps.access.v1:";

/** What the user is asked to allow, in the prompt's words. */
export const ACCESS_WORDS =
    "See your installed apps, their summaries and notices, and install or remove apps";

/**
 * `granted`: the apps the user said yes to. `revoked`: those whose access
 * was taken away. The permission prompt remembers a yes and has no way to
 * forget it, so a revoked app that asked again would be let in without the
 * user being asked: until that can be forgotten, a revoked app stays out.
 */
type Access = { granted: string[]; revoked: string[] };

const names = (value: unknown): string[] =>
    Array.isArray(value)
        ? value.filter((name) => typeof name === "string")
        : [];

const read = (user: string | undefined): Access => {
    let kept: Partial<Access> = {};
    try {
        kept = JSON.parse(localStorage.getItem(STORAGE_KEY + (user ?? "")) ?? "{}") ?? {};
    } catch {
        // Not what was written: as if never written.
    }
    const revoked = names(kept.revoked);
    return {
        // The home page, always; nobody that was revoked.
        granted: [
            ...new Set([HOME_PAGE_APP, ...names(kept.granted)]),
        ].filter((app) => !revoked.includes(app)),
        revoked,
    };
};

const write = (user: string, access: Access) =>
    localStorage.setItem(STORAGE_KEY + user, JSON.stringify(access));

/** The apps that may use the feed as `user`. For nobody: the home page. */
export const grantedApps = (user: string | undefined): string[] =>
    read(user).granted;

/** The page's app is not on the user's list. */
export class NotGranted extends Error {
    constructor() {
        super("not granted");
    }
}

/** RULE: a turn goes on only for an app on the user's list. */
const requireGranted = ({ caller, user }: PageTurn) => {
    if (!grantedApps(user).includes(caller)) throw new NotGranted();
};

/** `asPage`, refused (`NotGranted`) unless the page's app is on the list. */
export const granted =
    (asPage: AsPage): AsPage =>
    (pageOrigin, app, run) =>
        asPage(pageOrigin, app, (turn) => {
            requireGranted(turn);
            return run(turn);
        });

/**
 * The page asks for access. Returns once it has it. Throws `NeedsUser` if
 * the user has to be asked first (the page sends them to the prompt and
 * asks again afterwards), and an error if the user refused, the access was
 * revoked, or nobody is signed in.
 */
export const requestAccess = (asPage: AsPage, pageOrigin: string) =>
    asPage(pageOrigin, undefined, (turn) => {
        const { caller, user } = turn;
        const access = read(user);
        if (access.granted.includes(caller)) return;
        if (!user) throw new Error("Nobody is signed in");
        if (access.revoked.includes(caller))
            throw new Error("Access was revoked and cannot be asked for again");
        // The user's decision, and nobody else's.
        if (!turn.askUser(ACCESS_WORDS)) throw new Error("The user refused");
        write(user, { ...access, granted: [...access.granted, caller] });
    });

/**
 * Takes `app`'s access away, for the home page only. Returns who is left.
 * The home page's own access is not something to revoke.
 */
export const revokeAccess = (turn: PageTurn, app: string): string[] => {
    const user = homePageOnly(turn);
    if (app === HOME_PAGE_APP) throw new Error("The home page cannot be revoked");
    const access = read(user);
    write(user, {
        granted: access.granted.filter((name) => name !== app),
        revoked: [...new Set([...access.revoked, app])],
    });
    return grantedApps(user);
};

/** Who has access, for the home page only. */
export const listAccess = (turn: PageTurn): string[] =>
    grantedApps(homePageOnly(turn));

const homePageOnly = ({ caller, user }: PageTurn): string => {
    if (caller !== HOME_PAGE_APP)
        throw new Error("Only the home page may see or revoke access");
    if (!user) throw new Error("Nobody is signed in");
    return user;
};
