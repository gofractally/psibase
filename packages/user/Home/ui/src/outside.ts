// A page of ANOTHER network that an app in the dock asks for (main.ts,
// "another network"): which addresses may be asked for. Nothing here
// touches the page.

/** What the dock holds of such a page: the app it was opened for, that app's own number for it, and its origin. */
export type Outside = { app: string; id: number; origin: string };

/**
 * WHAT ALLOWING AN APP A HOST FOR ITS FILES MEANS, in the dock's own words: said IN the dock's question about a host
 * (approvals.ts `hostQuestion`), in sight, never behind a press. It says what the supervisor's own sentence says
 * (Supervisor `ui/src/host/outside.ts` `ALLOWING_MEANS`, OUTSIDE-HOSTS.md), by its subjects and with no word for a
 * header, and what the dock's question said before of the address.
 */
export const ALLOWING_MEANS = "The app can send that host anything it knows about you here. The host learns which network you came from and sees your network address.";
/** The same, where several servers are asked about at once and each is allowed by its own tick (approvals.ts `hostListWords`). */
export const ALLOWING_MEANS_EACH = "The app can send each server you allow anything it knows about you here. Each learns which network you came from and sees your network address.";

/** The most an address may be. */
export const MAX_ADDRESS = 2000;

/**
 * The address an app may ask the dock to open: `https`, no user name or
 * password in it, and NOT a host of this network (an app of this network
 * is opened in the dock as itself, with its own name over it). Undefined:
 * not one.
 */
export const outsideAddress = (href: unknown, where: { protocol: string; host: string }): { href: string; origin: string; host: string } | undefined => {
    if (typeof href !== "string" || href.length > MAX_ADDRESS) return undefined;
    let to: URL;
    try {
        to = new URL(href);
    } catch {
        return undefined;
    }
    if (to.protocol !== "https:" || to.username || to.password) return undefined;
    const root = where.host.slice(where.host.indexOf(".") + 1);
    if (to.host === root || to.host.endsWith(`.${root}`)) return undefined;
    return { href: to.href, origin: to.origin, host: to.host };
};
