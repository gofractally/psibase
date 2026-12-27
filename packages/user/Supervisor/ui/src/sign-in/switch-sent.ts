// A VISIT THE SWITCHING PAGE SENDS ON TO THE SIGN-IN PAGE (switch.ts
// `toSignIn`), noted where only this origin can write: this tab's
// sessionStorage. The sign-in page sends an address that asks for a switch
// (`switch=<name>`) to the switching page, which asks the visitor
// (account.ts); a visit that comes FROM the switching page must not be
// sent back there, and one the visitor already said yes to there is not
// asked about a second time. An address cannot say either: an app's page
// writes addresses. Good once, for the app and account it names, for a
// few seconds.
const KEY = "psibase.switch.sent.v1";
const GOOD_MS = 30_000;

export const noteSent = (app: string, account: string, confirmed: boolean): void => {
    try {
        window.sessionStorage.setItem(KEY, JSON.stringify({ app, account, confirmed, at: Date.now() }));
    } catch {
        // Not noted: the sign-in page sends the visitor to the switching page once more, which asks.
    }
};

/** The note for this app and account, taken out: `confirmed` as the switching page left it. Nothing if there is none. */
export const takeSent = (app: string, account: string): { confirmed: boolean } | undefined => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(KEY) ?? "null") as { app?: unknown; account?: unknown; confirmed?: unknown; at?: unknown } | null;
        window.sessionStorage.removeItem(KEY);
        if (!kept || kept.app !== app || kept.account !== account || typeof kept.at !== "number" || Math.abs(Date.now() - kept.at) > GOOD_MS) return undefined;
        return { confirmed: kept.confirmed === true };
    } catch {
        return undefined;
    }
};

// THE SIGN-IN PAGE SENDING ITSELF TO LOG AN ACCOUNT IN AGAIN (`relogin=<name>` in its own address): noted here the
// same way, by the page that sends, because an address cannot say it. `relogin` written by anybody else (an app's
// page, another site) would have the visitor's passkey asked for and the app entered as an account they never chose
// for it; it is honoured only with this note.
//
// WHICH ARRIVAL THE NOTE IS FOR IS DECIDED EXACTLY, BY NO CLOCK (gofractally/psibase#3359). The note holds A VALUE of
// the browser's own making, 16 bytes, new for each note, and the address this page sends itself to carries the same
// value beside the name (`relogin_state`). The arrival is this page's own where the two are the same; then, and
// whatever the arrival said, THE NOTE IS TAKEN OUT: one note, one arrival. An address anybody else wrote cannot carry
// the value: it is in no address but the one this page went to, which another origin's page cannot read. (Before,
// the note stood for half a minute for ANY address that named the same app and account.)
const RELOGIN_KEY = "psibase.sign-in.relogin.v1";
/** The address's parameter for the note's value. */
export const RELOGIN_STATE = "relogin_state";
/** A value: 16 bytes in hex. */
const VALUE = /^[0-9a-f]{32}$/;

/**
 * This page sends itself to log `account` in again, into `app`: THE NOTE IS LEFT, and what the address must carry is
 * answered: the name and the note's value. Where the tab kept nothing, the name alone: such an arrival is not this
 * page's own to anybody, and the visit ends at the accounts, which ask.
 *
 * `pressed`: A PERSON PRESSED FOR THIS ACCOUNT IN THIS APP, and the page sends itself on from that press (the
 * accounts' row, where the vault holds no key for the account: account.ts `enter`). The note says so, and the
 * address is given nothing of it. A page that sends itself by itself leaves the word out.
 */
export const reloginParams = (app: string, account: string, pressed = false): Record<string, string> => {
    try {
        const value = Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");
        window.sessionStorage.setItem(RELOGIN_KEY, JSON.stringify({ app, account, value, ...(pressed ? { pressed: true } : {}) }));
        return { relogin: account, [RELOGIN_STATE]: value };
    } catch {
        return { relogin: account };
    }
};

/**
 * THE NOTE OF THIS ARRIVAL, where it is the one this page sent itself to: the note is for this app and this account,
 * and `value` (what the address carries as `relogin_state`) is the note's own. `pressed`: whether the note says a
 * person pressed for it (exactly `true`; anything else in its place is no press). Nothing where the arrival is not
 * this page's own. The note is taken out either way.
 */
export const takeReloginNote = (app: string, account: string, value: unknown): { pressed: boolean } | undefined => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(RELOGIN_KEY) ?? "null") as { app?: unknown; account?: unknown; value?: unknown; pressed?: unknown } | null;
        window.sessionStorage.removeItem(RELOGIN_KEY);
        const own = !!kept && kept.app === app && kept.account === account && typeof value === "string" && VALUE.test(value) && kept.value === value;
        return own ? { pressed: kept.pressed === true } : undefined;
    } catch {
        return undefined;
    }
};

/** Whether this arrival is the one this page sent itself to (`takeReloginNote`). The note is taken out either way. */
export const takeRelogin = (app: string, account: string, value: unknown): boolean => takeReloginNote(app, account, value) !== undefined;

// THE SIGN-IN PAGE SENDING ITSELF TO GET A NAMED ACCOUNT BACK, or to change a named account's imported key to the
// passkey (`intent=recover|import` with `account=<name>` in its own address): noted the same way, by the page that
// sends. The address with a name in it has the passkey asked for at once and, for an account this passkey holds,
// enters the address's app as it; written by anybody else it would do that for an app the visitor never chose. It
// is honoured only with this note. Without it the name is dropped, and the page asks for one as it does of anyone.
// Good once, for the app, the intent and the account it names: for half a minute where the page goes straight
// there, for half an hour where it goes by the provider's page first (`byProvider`).
const TAKEOVER_KEY = "psibase.sign-in.takeover.v1";
const BY_PROVIDER_MS = 30 * 60 * 1000;

export const noteTakeover = (app: string, intent: string, account: string, byProvider = false): void => {
    try {
        window.sessionStorage.setItem(TAKEOVER_KEY, JSON.stringify({ app, intent, account, at: Date.now(), ms: byProvider ? BY_PROVIDER_MS : GOOD_MS }));
    } catch {
        // Not noted: the visit asks for the account's name.
    }
};

/** Whether this page left the note for this app, intent and account; it is taken out either way. */
export const takeTakeover = (app: string, intent: string, account: string): boolean => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(TAKEOVER_KEY) ?? "null") as { app?: unknown; intent?: unknown; account?: unknown; at?: unknown; ms?: unknown } | null;
        window.sessionStorage.removeItem(TAKEOVER_KEY);
        const ms = kept?.ms === BY_PROVIDER_MS ? BY_PROVIDER_MS : GOOD_MS;
        return !!kept && kept.app === app && kept.intent === intent && kept.account === account && typeof kept.at === "number" && Date.now() - kept.at >= 0 && Date.now() - kept.at <= ms;
    } catch {
        return false;
    }
};
