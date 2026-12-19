// WHERE "Open Home" GOES: Home, on this page's own network. A plain link: Home does its own sign-in if it needs one.
//
// Who the page is shown to (a visitor's "Log in" and "Sign up", or the account's mark and "Open Home") is decided in
// index.html before the first picture, from the cookie of the network's domain that Home keeps; nothing of it is here.

/** `at`: this page's `location` (`https://www.<root>/`). Home's address on the same network. */
export const homeAddress = (at: Pick<Location, "protocol" | "host">): string =>
    `${at.protocol}//home.${at.host.slice(at.host.indexOf(".") + 1)}/`;

/**
 * WHERE A FEATURED APP'S LINK GOES: that app's place in Home (`https://home.<root>/@<app>/`), never the app's own
 * address. Every app is used in Home. Undefined: not an app's name; the link then keeps the page's own address.
 */
export const appInHome = (at: Pick<Location, "protocol" | "host">, app: string | undefined): string | undefined =>
    app !== undefined && /^[a-z][a-z0-9-]{0,17}$/.test(app) && !app.endsWith("-") ? `${homeAddress(at)}@${app}/` : undefined;
