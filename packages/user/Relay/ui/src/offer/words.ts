export const WAITING = "One moment…";
export const NOBODY_ASKED = "This window answers another network's page. Nothing has asked.";
export const ANSWERED = "Done. You can close this window.";
export const answeredTo = (network: string) => `${network} asked which network this is, and was told. Nothing was signed.`;
/** Another network asks to be connected here too. */
export const asksToConnect = (network: string) => `Connect ${network} here too?`;
export const ASKS_NOTE = "You sign once, as the account signed in here. Connecting moves nothing of yours.";
export const SIGN_IN_FIRST = "Sign in to connect it: an account here connects it.";
export const CONNECTING = "Connecting…";
/** Its profile kept here with the same press: what that costs and gives, in one line. */
export const KEEP_TOO = "Keep its profile here too: a little of your storage, and everyone on this network sees its name, description and icon.";
export const NOT_KEPT = "Its profile was not kept here: it can be kept later from Networks.";
export const connectedHere = (name: string) => `${name} is connected here.`;
export const ALREADY_HERE = "It is connected here already.";
export const BACK_TO_IT = "You can go back to the page you came from.";
export const SECURED = { many: "Secured by its block producers", one: "Secured by any one of its block producers" } as const;
