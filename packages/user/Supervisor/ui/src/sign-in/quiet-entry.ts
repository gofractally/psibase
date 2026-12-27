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
// was. With TWO exceptions, both of rule 1 alone (rules 5 and 6):
//
// 5. THE DOCK'S OWN ROUND THAT CAME WITH THE VAULT'S REQUEST LEAVES THE NOTE
//    OF RULE 1 TOO (`leavesNote`; gofractally/psibase#3359). The dock sends
//    the tab here where this device could not sign for the account
//    (`asked=1`, Home ui key-round.ts), and in a browser that keeps the
//    vault's storage apart the round carries a request of the vault's frame
//    under the dock's pages (`enter`): the keys there are to be placed
//    again. That round is not quiet, and must not be: it is there to ask
//    for the passkey where one is needed. Without the note the vault's own
//    page put its question, "Let <the dock> use <account>?", for a grant
//    that was given before and still stands. With it, that page decides as
//    it does for the round of rule 1, BY ITS OWN TWO CONDITIONS, which this
//    page cannot answer for it (Vault enter/again.ts): its own copy needed
//    no passkey, and its record says this app was given this account at
//    the epoch that stands. A vault locked by its holder or a key that
//    went, a sign-out since, an app never given the account: the question,
//    as ever.
//    ONLY THE DOCK'S ROUND (sign-in/key-again.ts `isDockRound`), ONLY WITH A
//    REQUEST, ONLY WHERE THIS PAGE'S RECORD HAD THE DOCK ENTERED AS THE
//    ACCOUNT when the round came. And only the note: rules 2 to 4 are not
//    extended to it (it does not go on without a login, a login is taken
//    back as in any round a person pressed for, and it is never sent
//    straight back).
//
// 6. THE ROUND THAT TAKES UP AN ARRIVAL LEAVES THE NOTE OF RULE 1 TOO
//    (`leavesNote`; gofractally/psibase#3413). A sign-up ends on the vault's
//    own page, which sends the person straight to the app. In a browser
//    that keeps a framed page's storage apart, the supervisor's frame there
//    sends them round by this page once, at once (../arrive.ts): this
//    page's own session is made from the guest's login, which is good for
//    two minutes, and nothing else brings a new person to a sign-in page
//    in that time. The round comes from the app's entering page with the
//    request of the vault's frame under the app's pages (`enter`), is not
//    quiet, and goes by the vault's own page: the frame here has no key of
//    an account that was made on the vault's own page. Without the note
//    that page put its question, "Let <app> use <account>?", at the end of
//    every sign-up, for the grant it had made itself a moment before. With
//    it, that page decides as it does for the rounds of rules 1 and 5, BY
//    ITS OWN TWO CONDITIONS (Vault enter/again.ts): where they do not hold
//    (the app was never given the account, as where the sign-up began at
//    another host's page; a sign-out since; a vault locked or a key that
//    went), the question, as ever.
//    ONLY THE ROUND IN WHICH THIS LOAD TOOK THE ARRIVAL UP, for the account
//    and the app of that arrival (../arrived-list.ts `settleArrivals`, which
//    empties the note before anything else, and `arrivedAt`: a later round
//    finds no arrival, and one whose app was logged out of since is not
//    taken up at all); ONLY WITH A REQUEST; and ONLY WHERE THIS PAGE'S
//    RECORD HAS THE APP ENTERED AS THE ACCOUNT, which is what the note says.
//    The taking up wrote that into the record on this same load, so it
//    holds wherever an arrival was taken up; it is asked all the same, so
//    that the note never says what the record, as read, does not. And only
//    the note: rules 2 to 4 are not extended to it, as for rule 5. They
//    take the round alone, and are not told of an arrival.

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

/** What the page knows of a round that is not quiet, for rules 5 and 6: what its address says, and what this load took up. */
export interface DockRound {
    /** The round is the dock's own (sign-in/key-again.ts `isDockRound`: `asked=1`, and the app is the dock). */
    dock: boolean;
    /** It came with a request of the vault's frame under the app's pages (`enter`). */
    withRequest: boolean;
    /** This load took up an arrival of the round's account at the round's app (../arrived-list.ts `arrivedAt`, of what `settleArrivals` answered). Not said: none. */
    arrival?: boolean;
}

/**
 * WHETHER THE NOTE IS LEFT for the visit to the vault's own page (rules 1, 5 and 6): in the round of rule 1; in the
 * dock's own round that came with the vault's request; and in the round with the vault's request in which this load
 * took up an arrival of the account at the app. In each only where this page's record had the app entered as the
 * account. Asked in ONE place, where the tab is sent to the vault's own page (main.ts `submitSession`). What the round
 * is for the rules 2 to 4 is not asked here and is not changed by it: `tellsVault` and the others take the round alone.
 */
export const leavesNote = (round: QuietEntry, address: DockRound): boolean =>
    round.entered && (round.quiet || (address.withRequest && (address.dock || address.arrival === true)));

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

/**
 * THE WORDS OF THE PASSING SCREEN, which stands while a visit that is signed in already goes on to the app (main.ts
 * `begin`): its heading, and the line under it. "Welcome back" to whoever comes back. NOT IN THE ROUND THAT TAKES UP
 * AN ARRIVAL of the account at the app (`arrival`: rule 6, and the same round for an arrival whose keys are not under
 * the app's pages; gofractally/psibase#3413): that person signed up a moment ago and was never away, and the screen
 * passes at the end of every sign-up where storage is kept apart. It says only that it goes on. `host`: the app's
 * host, where the address names an app; with none, no line.
 */
export const passingWords = (arrival: boolean, host?: string): [heading: string, line: string] => [arrival ? "One moment" : "Welcome back", host ? `Opening ${host}` : ""];
