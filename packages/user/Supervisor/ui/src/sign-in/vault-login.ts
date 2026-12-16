// THE APP'S SIGN-IN, SIGNED ON THE VAULT'S OWN PAGE, where this page's frame of the vault cannot sign it.
//
// An account is signed in to an app with a sign-in its own key signs. On this page that is the vault's frame's to
// do (`loginFor`: the plugins ask it). In a browser that keeps a framed origin's storage apart from that origin's
// own page, the frame here may hold no key of an account whose key the vault's own page holds (the account was made
// there, and came by none of these pages): asked to sign, it has none, and the person was sent to their passkey for
// a key the vault's page had all along. So, there, the frame is not asked. The vault's own page, which the last
// step goes by in such a browser anyway (main.ts `submitSession`), is asked for the sign-in too (`login=1`); it
// signs it only on the person's word and leaves it with the node for the app. Back here, the frame takes it
// (`pk/login-for`) and this origin has the app's host given its session (login-exchange.ts), before the last step.
//
// Where nothing waits on the way back (the vault's page signed none, or it was taken already), the account's
// passkey is asked for as before: that puts its key in this page's frame, which signs from then on.
import type { HandOver } from "./last-step";

/** Where this page stands with the vault: whether it is the tab's own page, whether its frame of the vault shares the vault's own storage, and whether that frame keeps the account's signing key (undefined: it could not be asked). */
export interface Place {
    top: boolean;
    shared: boolean;
    kept: boolean | undefined;
}

/**
 * Whether the app's sign-in is signed on the vault's own page: only where this page's frame of the vault is KNOWN to
 * be kept apart and KNOWN to hold no key of the account. Everywhere else it is signed here, as it always was.
 */
export const signsAtVault = (place: Place): boolean => place.top && !place.shared && place.kept === false;

/**
 * THE RETURN LEG: the account whose sign-in is to be taken now, or nothing. Only where this tab's own record of a
 * hand-over it began says a sign-in was asked for (`login`), for this app and path, a moment ago, and this address
 * is the very one the vault's page was asked to come back to. `vg=1` is a word in an address, which anybody can
 * write: without the record nothing is taken.
 */
export const loginLeg = (kept: HandOver | undefined | null, here: { app: string; path: string; address: string; now: number }): string | undefined => {
    if (!kept || kept.login !== true || typeof kept.account !== "string" || !kept.account) return undefined;
    if (kept.app !== here.app || kept.path !== here.path || kept.back !== here.address) return undefined;
    if (!(here.now - kept.at >= 0 && here.now - kept.at < 10 * 60 * 1000)) return undefined;
    return kept.account;
};

export interface VaultLoginWays {
    /** What the vault's own page left for `app`, taken through this page's frame of the vault: `account`'s sign-in, or nothing. */
    take: (app: string, account: string) => Promise<string | undefined>;
    /** The sign-in made the app host's session (login-exchange.ts). */
    exchange: (appOrigin: string, login: string) => Promise<boolean>;
}

/** Takes `account`'s sign-in to `app` and has the app's host given its session. False where none waited or it was not accepted. */
export const signInFromVault = async (ways: VaultLoginWays, app: string, account: string, appOrigin: string): Promise<boolean> => {
    const login = await ways.take(app, account).catch(() => undefined);
    if (!login) return false;
    return ways.exchange(appOrigin, login).catch(() => false);
};
