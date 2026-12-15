// WHICH PASSKEY BRINGS AN ACCOUNT TO THIS BROWSER ("Recover it", "Sign in with a key file"): the one the device has,
// asked for first; a new one only when the device has none that was chosen, and then only on a press of a button
// that says a passkey will be made. A passkey's keys for an account are the passkey's own: a second passkey made on
// a second attempt is a second set of keys for one account, and the person cannot tell which the account was given.

/** How the step stands when it is entered: from a press on this page, or back from the vault's page. */
export interface TakeoverStanding {
    intent: "recover" | "import";
    /** The person pressed the button that says a passkey will be made. */
    make: boolean;
    /** Back from the vault's page with what a passkey unlocked. */
    unlocked: boolean;
    /** Back from the vault's page with no passkey used: none was chosen, or the device has none. */
    noneChosen: boolean;
}

export type TakeoverStep =
    /** Go on with what the passkey unlocked. */
    | "use"
    /** Ask the device for a passkey it has. */
    | "get"
    /** Make a passkey: the person pressed for it. */
    | "make"
    /** No passkey was chosen: offer to make one, by name. Nothing is made until the press. */
    | "offer-make"
    /** A key file: the passkey this browser last used, looked for as a sign-in does. */
    | "auto";

export const takeoverStep = (at: TakeoverStanding): TakeoverStep => {
    if (at.unlocked) return "use";
    if (at.intent === "import") return "auto";
    if (at.make) return "make";
    if (at.noneChosen) return "offer-make";
    return "get";
};

/** The button that makes a passkey says so, and for which account. */
export const makePasskeyLabel = (account: string) => `Make a passkey for ${account}`;
/** What the page says with it. */
export const NO_PASSKEY_USED = "No passkey was used. If this device has none for this network, make one.";
