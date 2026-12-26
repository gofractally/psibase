// A QUIET ROUND INTO AN APP THIS PAGE'S OWN RECORD HAS ENTERED AS THE ACCOUNT
// (gofractally/psibase#3208).
//
// A browser that keeps a framed page's storage apart drops, when it ends,
// what the frames under a page had stored (Safari): the keys under an app's
// pages, and the key the vault's frame under THIS page signs an app's login
// with. Its cookies stay, so the app's host still takes the browser for the
// account, and this page's own record still has the app entered as it. The
// app's page then starts a quiet round by itself (quiet.ts), and what was
// there before the browser ended is put back with nothing asked: the
// vault's own page gives the app's pages their keys again, where its own
// records say the same (Vault enter/again.ts). The small rules of that
// round are here, away from the page, so that they can be held by a test.
//
// 1. THE VAULT IS TOLD, for the one visit to its own page, that this page's
//    record has the app entered as the account (`tellsVault`). The record
//    is read AS IT STOOD when the round came: before the round writes its
//    own choice into it.
// 2. THE ROUND GOES ON WITHOUT A LOGIN where one cannot be made for want of
//    the key (`goesOnWithoutLogin`): the app's login is the one its host
//    has kept, and the keys are what is on the way. Only where there is a
//    vault's own page to go by; anywhere else the vault has no key at all
//    and the round ends as it did.
// 3. A LOGIN THE ROUND DID NOT MAKE IS NOT TAKEN BACK (`takesLoginBack`).
//    Where the vault's own page gives the app's pages nothing, the round's
//    login is undone, so that the app's host does not take the visitor for
//    an account the page's own frames cannot act as. In such a round the
//    login may be older than the round (the plugins held the app's session
//    as the account before, or the account arrived at the app by itself):
//    taking that back would sign the app out for a round nobody pressed
//    for, and leave the passkey as the only way back in.
//
// 4. WITH NO SESSION OF THIS PAGE'S OWN THE ROUND ENDS WHERE IT BEGAN
//    (`goesStraightBack`). The page's own session lapsed, or the account
//    came by none of these pages: going on would take the passkey, and
//    nobody asked. The visitor is sent back to the page they opened, which
//    says what it has to; they are not left on this page's first screen,
//    which they never asked for.
//
// A round a person pressed for is none of this: everything there is as it
// was.

/** What kind of round it is, for these rules. */
export interface QuietEntry {
    /** Nobody pressed for it: an app's page started it by itself (quiet.ts). */
    quiet: boolean;
    /** This page's own record had the app entered as the account when the round came (device.ts `choiceFor`). */
    entered: boolean;
}

/**
 * What became of the app's login in the round: `made` (signed in now, where
 * the plugins held no session of the app as the account), `held` (they held
 * one already, and it was used), or `none` (no login was made here: the
 * account arrived at the app by itself, or the login could not be made).
 */
export type Login = "made" | "held" | "none";

/** Whether `failure` says that no key for the account is kept where the login would be signed. */
export const forWantOfKey = (failure: unknown): boolean => /No key for this account/.test(failure instanceof Error ? failure.message : String(failure));

/** Whether the vault is told, for its own page, that this page's record has the app entered as the account. */
export const tellsVault = (round: QuietEntry): boolean => round.quiet && round.entered;

/**
 * THE NOTE'S MARK, out of what the vault's frame answered when it was told
 * (`pk/entered`): it goes in the one address this page sends the tab to
 * (enter.ts `vaultPageAddress`), so that the vault's own page takes the
 * note for that visit and no other, and asks the node for none where no
 * address says one was left (Vault enter/again.ts). Nothing where the
 * answer holds none: the vault's page then asks as ever.
 */
export const noteMark = (answer: unknown): string | undefined => {
    const mark = (answer as { mark?: unknown } | null | undefined)?.mark;
    return typeof mark === "string" && /^[A-Za-z0-9_-]{22}$/.test(mark) ? mark : undefined;
};

/**
 * Whether the round goes on although the app's login could not be made
 * (`failure`). `apart`: the vault's frame in this page does not see the
 * vault's own storage, so there is a vault's own page to go by.
 */
export const goesOnWithoutLogin = (round: QuietEntry, apart: boolean, failure: unknown): boolean => round.quiet && round.entered && apart && forWantOfKey(failure);

/** Whether the app's login is taken back where the vault's own page gave the app's pages nothing. */
export const takesLoginBack = (round: QuietEntry, login: Login): boolean => login === "made" || !(round.quiet && round.entered);

/** Whether a round ends at once, back at the page it came from: nobody pressed for it, and this page holds no `session` of its own to go on with. */
export const goesStraightBack = (quiet: boolean, session: boolean): boolean => quiet && !session;
