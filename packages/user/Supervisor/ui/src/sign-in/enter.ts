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
//
// THE VAULT'S FRAME IN THIS PAGE IS KEPT APART TOO, where the one under an
// app's pages is, and it signs an account's sign-in to an app. A sign-up
// makes the passkey on the vault's own page and never passes this one, so
// that frame then has no key for the new account (gofractally/psibase#3252).
// The page does not ask for the passkey for that. It asks its vault frame
// for a request of its own, sends it with the visitor to the vault's own
// page (`signer`), where they are going anyway, and takes back what that
// page sealed for the frame (`vk`, in the fragment), which it hands to the
// frame and puts in no address. The rules of that are here: `owesLogin`,
// `carriedKeyText`, `finishedByThePage`.
import { forNodeOwn } from "./node-own";
import { forWantOfKey } from "./quiet-entry";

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

/**
 * What came back from the vault's page beside the grant (`vk`), if it is of the form an account's sealed signing
 * key has: the base64url alphabet alone, at most 1,024 characters. It is the vault's, for the vault's frame in this
 * page, which alone can open it. Anything else is nothing, and the frame is not asked.
 */
export const carriedKeyText = (value: string | null | undefined): string | undefined =>
    typeof value === "string" && /^[A-Za-z0-9_-]{1,1024}$/.test(value) ? value : undefined;

/**
 * BACK FROM THE VAULT'S OWN PAGE (`vg=1` in this page's address): what the address says, EACH TEXT TAKEN ONLY IN ITS
 * OWN FORM (`grantText`, `carriedKeyText`: anything else is nothing), and the address as it stands once the two marks
 * and the fragment are out of it (`here`), which is the address the vault's page was asked to come back to if this is
 * that round coming back. `error`: why the vault's page gave nothing, where it says so.
 */
export const readReturn = (href: string): { here: string; sealed: string | undefined; carried: string | undefined; error: string | null } => {
    const here = new URL(href);
    const fragment = new URLSearchParams(here.hash.slice(1));
    const error = here.searchParams.get("vg_error");
    for (const name of ["vg", "vg_error"]) here.searchParams.delete(name);
    here.hash = "";
    return { here: here.href, sealed: grantText(fragment.get("vg")), carried: carriedKeyText(fragment.get("vk")), error };
};

/**
 * WHETHER THIS TAB'S RECORD IS OF THE ROUND THAT IS NOW BACK (main.ts `resumeHandOver`). The marks and the fragment
 * are words in an address, and a page that holds the window can write them while the visitor is on the vault's
 * page: what follows them posts the session with what the fragment carried, or takes the app's sign-in back. So the
 * record has to be the one this tab kept a moment ago FOR THIS VERY ADDRESS, whole (`back`: where the vault's page
 * was asked to come back to), and not only for an app and a path of the same names: an address with anything else
 * in it is not the round's, whatever it says. As the return that is made at once holds it (last-step.ts).
 * `here`: this page's address without the marks and the fragment (`readReturn`).
 *
 * THE ADDRESS IS WHAT IS COMPARED, AND NOT THE APP'S NAME BESIDE IT IN THE RECORD. The address has the app and the
 * path the visitor asked for in it. The record's `app` is the name the round signed the account in under, which is
 * found after the address is read and is not always the name in it: a name whose host the node redirects to another
 * app's is signed in under that app's, and the network's own name is `www` for the plugins (main.ts `start`,
 * `nameForPlugins`). Compared with the name in the address, such a round's own return was taken for nobody's.
 *
 * AND NEVER A RECORD OF A ROUND INTO ONE OF THE NODE'S OWN SERVICES (node-own.ts `forNodeOwn`; gofractally/
 * psibase#3386): by the name it has for the app, or by where its last step posts. This page keeps none; one that is
 * found is finished by nobody.
 */
export const returnsTo = (kept: { back?: unknown; at?: unknown; app?: unknown; action?: unknown } | null | undefined, here: string, now: number): boolean =>
    !!kept && typeof kept.back === "string" && kept.back === here && typeof kept.at === "number" && now - kept.at < 10 * 60 * 1000 && !forNodeOwn(kept);

/**
 * WHAT BECOMES OF THE REQUEST THE VAULT'S FRAME HERE KEEPS WAITING (passkey.ts `vaultKeyRequest`) when the visitor is
 * back from the vault's page. IT DOES NOT OUTLIVE THE ROUND IT WAS MADE FOR, whichever way the round ended:
 * - `answer`: this tab's record says the frame gave a request for this round, the vault's page reports no refusal,
 *   and a text in a sealed key's form came back: it is handed to the frame, which uses the request up
 *   (`vaultKeyFinish`), whether or not it opens.
 * - `none`: the record says the frame gave no request for this round (it keeps a key, or shares the vault's storage).
 * - `drop`: everything else. The visitor said "Not now"; nobody was there to ask; the vault's page stopped; it came
 *   back with nothing sealed for the frame; or this tab has no record of the round at all (`kept` undefined: none,
 *   one for another address, an old one).
 * `kept`: the tab's record, only where it is this round's (`returnsTo`).
 */
export const requestOnReturn = (kept: { keyAsked?: unknown; account?: unknown } | undefined, back: { carried: string | undefined; error: string | null }): "answer" | "none" | "drop" => {
    if (!kept) return "drop";
    if (kept.keyAsked !== true) return "none";
    return !back.error && back.carried !== undefined && typeof kept.account === "string" && kept.account !== "" ? "answer" : "drop";
};

/**
 * WHETHER THE APP'S LOGIN IS OWED (gofractally/psibase#3252): it could not be made (`failure`), and instead of
 * asking for the account's passkey here the page goes on to the vault's own page, which hands the vault's frame in
 * this page the account's signing key in the visit in which the person lets the app use the account. The login is
 * made when the visitor is back, with that key, and not before.
 *
 * Only where all of this holds:
 * - the failure is that no key for the account is kept where the login is signed;
 * - `apart`: this page is not in a frame and its vault frame does not see the vault's own storage, so there is a
 *   vault's own page to go by (anywhere else the vault has no key at all, and the passkey is the way);
 * - a person pressed for the round (not `quiet`): a round nobody pressed for has rules of its own (quiet-entry.ts);
 * - the account has a passkey (not `keyFile`): one signed in from a key file has no vault to take a key from;
 * - not `cameBackWithout`: this tab was back from the vault's page a moment ago with a login owed and no key came
 *   with it. Then the passkey is asked for, as it was before, and the visitor is not sent round again.
 */
export const owesLogin = (round: { quiet: boolean; apart: boolean; keyFile: boolean; cameBackWithout: boolean }, failure: unknown): boolean =>
    forWantOfKey(failure) && round.apart && !round.quiet && !round.keyFile && !round.cameBackWithout;

/**
 * Whether the return from the vault's page is FINISHED BY THE PAGE ITSELF (main.ts `resumeHandOver`) and not at
 * once, before anything of the page runs (last-step.ts): the vault's frame here was asked for a request (`keyAsked`:
 * what came back is handed to it first), or the app's login is owed (`loginOwed`: it is made first). The session is
 * posted only after both. `kept`: this tab's record of the visit.
 */
export const finishedByThePage = (kept: { keyAsked?: unknown; loginOwed?: unknown }): boolean => kept.keyAsked === true || kept.loginOwed === true;

/**
 * BACK FROM THE VAULT'S OWN PAGE AS AN ACCOUNT THE DOCK HAS SIGNED OUT SINCE THE TAB LEFT (gofractally/psibase#3409):
 * WHAT THE RETURN IS READ AS. An account the dock signed out is in again only by its own log-in on the sign-in page.
 * Not by what the vault's page carries back: this page cannot tell whether the account's passkey was asked for there
 * (where the vault's own storage still keeps a key of the account, nothing is asked), and the app's login made with
 * the key it sealed, and the session posted after it, would let the account in on the vault's word.
 *
 * So such a return is read as ONE THAT BROUGHT NO KEY, WITH THE APP'S LOGIN OWED: the address without its fragment
 * (nothing sealed for the vault's frame here, and no grant for the app's pages), and the tab's record with
 * `loginOwed`. main.ts `resumeHandOver` is handed that before it reads either, and its own "no key came" branch does
 * the rest, as for any return that brought none: the frame's waiting request is dropped (`requestOnReturn`), nothing
 * is handed to the frame, no login is made, NOTHING IS POSTED, and the first screen's log-in for that name follows.
 *
 * Nothing (the return is read as it stands) where the record is not this tab's own for this very address
 * (`returnsTo`), or cannot be read, or names nobody; where the vault's page reports a refusal (that return posts
 * nothing, and is the refusal's branch to end); and where the round's account is not signed out (`out`: sign-in/
 * device.ts `signedOutHere`, asked of the record's own account and of nothing an address says).
 *
 * `tab`: the page's address as it came, its record of the round as kept (the text; null: none), and the time.
 */
export const refusedReturn = (tab: { href: string; kept: string | null; now: number }, out: (account: string) => boolean): { href: string; kept: string } | undefined => {
    let kept: { back?: unknown; at?: unknown; app?: unknown; action?: unknown; account?: unknown } | null;
    try {
        kept = JSON.parse(tab.kept ?? "null") as typeof kept;
    } catch {
        return undefined;
    }
    const { here, error } = readReturn(tab.href);
    if (!kept || !returnsTo(kept, here, tab.now) || error) return undefined;
    if (typeof kept.account !== "string" || kept.account === "" || !out(kept.account)) return undefined;
    const read = new URL(tab.href);
    read.hash = "";
    return { href: read.href, kept: JSON.stringify({ ...kept, loginOwed: true }) };
};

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
    to: { account: string; app: string; back: string; handle?: string; owner?: string; active?: string; keyFile?: boolean; quiet?: boolean; entered?: string; signer?: string; byKey?: boolean },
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
        // The vault's frame in THIS page keeps no key of the account's and gave a request for one to be carried to it
        // (passkey.ts `vaultKeyRequest`): passed on as it came, as `enter` is.
        ...(to.signer ? { signer: to.signer } : {}),
        // THE ACCOUNT SIGNS IN HERE WITH ITS SECRET KEY (`byKey`: this browser's record, device.ts `signsInHere`): where
        // the vault's page has to ask for what opens the account, it asks for the key, and names no passkey by the id
        // its vault was made with, which stands in for one (Vault enter/passkey-visit.ts; gofractally/psibase#3310).
        ...(to.byKey ? { other: "1" } : {}),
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
