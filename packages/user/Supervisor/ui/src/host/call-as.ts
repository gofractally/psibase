// A CALL MADE AS A NAMED ACCOUNT (common-lib `clientPlugin().callAs`,
// `account.call`; gofractally/psibase#2390).
//
// A page shows one account. Its app may meanwhile have been entered as
// another (a switch in another tab), and the page, not yet told or not
// listening, would go on asking: a transfer typed under one name would be
// made by the other. So the page says, with the call, whom it shows, and
// the frame makes the call only if the host the page is attached to runs
// as exactly that account. That host submits as its own user and as nobody
// else (`Supervisor.hostSubmit` refuses when the app is no longer entered
// as that user), so from the page's word to the transaction one name holds.
//
// A call without a name is made as before.

/** Whoever it is, in words. */
const named = (user: string) => (user ? user : "nobody");

/**
 * Why a call asked for as `asked` ("": nobody; undefined: no name given) is
 * not made by a host that runs as `runsAs`; undefined if it is made.
 */
export const refusedAs = (asked: string | undefined, runsAs: string): string | undefined =>
    asked === undefined || asked === runsAs ? undefined : `this app is entered as ${named(runsAs)}, not as ${named(asked)}: nothing was done`;
