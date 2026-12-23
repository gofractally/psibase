// What the sign-in page carries for the vault on the way into an app
// (gofractally/psibase#2334, "keys in each app's partition"; the node's
// part is gofractally/psibase#2380).
//
// A visitor who is not signed in to an app is sent by the node to an
// entering page on the app's own host, which holds the vault's frame. That
// frame gives the page a REQUEST, and the page sends the visitor here with
// it (`enter`), and a second time at most with `enterAgain=1`. The request
// is the vault's: this page passes it on to the vault's own page byte for
// byte, in the address, and never reads, logs or keeps it.
const query = new URLSearchParams(window.location.search);

/** The two parameters as they came, for every address of this page that carries the destination on. */
export const enterParams = (): Record<string, string> => {
    const enter = query.get("enter");
    if (!enter) return {};
    return { enter, ...(query.get("enterAgain") === "1" ? { enterAgain: "1" } : {}), ...(viaEnteringPage() ? { via: "enter" } : {}) };
};

/**
 * Whether it was the app's ENTERING PAGE ITSELF that sent the visitor (it says so: `via`), and not a page of the
 * app's own that asked the vault's frame for a request and came with it. Only the entering page's frame is known
 * to have left its one-time key with the node for the app (gofractally/psibase#2390).
 */
export const viaEnteringPage = (): boolean => query.get("via") === "enter" && query.has("enter");

/** Whether a navigation that names `referrer` as where it came from was sent by a page of the app at `appOrigin`. */
export const sentByApp = (referrer: string, appOrigin: string): boolean => {
    try {
        return referrer !== "" && new URL(referrer).origin === new URL(appOrigin).origin;
    } catch {
        return false;
    }
};

/**
 * What came back from the vault's page in an address fragment, if it is of the form a sealed grant or a statement
 * has (the base64url alphabet and dots, at most 16,384 characters): only that is ever put in the last step's
 * address. Anything else is nothing.
 */
export const grantText = (value: string | null | undefined): string | undefined =>
    typeof value === "string" && /^[A-Za-z0-9._-]{1,16384}$/.test(value) ? value : undefined;

/** Whether this page was opened from an app's entering page. */
export const fromEnteringPage = (): boolean => query.has("enter");
/** And for the second time. */
export const enteringAgain = (): boolean => query.get("enterAgain") === "1";

/**
 * THE LAST STEP's address. Opened with `enter`, the session goes back to the
 * app's entering page: `<app>/common/enter`, with the sealed grant, when the
 * vault returned one (or, where the app's pages hold the account's keys
 * already, the vault's signed statement of who the app is entered as: it
 * travels in the grant's place), in the FRAGMENT (which no server is sent) and
 * `again=1` among the fields on the second round. Opened without, it is
 * `/common/accept-session`, as it always was, and a grant is not sent
 * anywhere. `from`: this page's own query.
 */
export const lastStep = (appOrigin: string, from: URLSearchParams, sealedGrant?: string): { action: string; again: boolean } => {
    if (!from.get("enter")) return { action: `${appOrigin}/common/accept-session`, again: false };
    return {
        action: `${appOrigin}/common/enter${sealedGrant ? `#grant=${sealedGrant}` : ""}`,
        again: from.get("enterAgain") === "1",
    };
};

/**
 * The address of the vault's own page on the way into an app
 * (`/grant.html`), with the request, if this page was opened with one,
 * passed on as it came.
 */
export const vaultPageAddress = (
    vaultOrigin: string,
    from: URLSearchParams,
    to: { account: string; app: string; back: string; handle?: string; owner?: string; active?: string; keyFile?: boolean; quiet?: boolean; entered?: string },
): string => {
    const enter = from.get("enter");
    return `${vaultOrigin}/grant.html?${new URLSearchParams({
        account: to.account,
        app: to.app,
        ...(enter ? { enter } : {}),
        ...(to.handle ? { pk: to.handle } : {}),
        ...(to.owner !== undefined && to.active !== undefined ? { owner: to.owner, active: to.active } : {}),
        // An account signed in from a key file has no passkey and no vault: the vault's page is told.
        ...(to.keyFile ? { keyfile: "1" } : {}),
        // The app sent the visitor here by itself: the vault's page asks nothing (it hands nothing over if it would have to).
        ...(to.quiet ? { quiet: "1" } : {}),
        // The vault was told a moment ago that this page's record has the app entered as the account (`entered`: the
        // mark of the note it left, passkey.ts `tellVaultEntered`): the note is this visit's, and this address alone
        // says that one was left. Without it the vault's page asks the node for none.
        ...(to.entered ? { en: to.entered } : {}),
        return: to.back,
    })}`;
};

/**
 * What the vault's passkey page is told when a NEW account's passkey is made
 * on the way into `app` from its entering page: the app and the request, as
 * it came. The vault then makes the app's pages their keys in that visit
 * (the sealed grant comes back in the fragment: passkey.ts `takeReturn`),
 * and its own page is not visited after the account is created. Nothing
 * where this page was not opened from an entering page.
 */
export const newAccountParams = (from: URLSearchParams, app: string): Record<string, string> => {
    const enter = from.get("enter");
    return enter ? { app, enter } : {};
};
