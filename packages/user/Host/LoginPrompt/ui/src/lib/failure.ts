// WHAT THE PROMPT SAYS WHERE A CALL OF ITS PLUGIN DID NOT GO THROUGH.
//
// The prompt's plugin answers a failure as an error (host:login-prompt/api: `can-create-account`, `create-account`,
// `connect-account` and `accept-invite` each have a `result`), and the page's call is rejected with it. ONE FACT,
// SAID ONCE: the page says in its own sentence what did not happen, and the reason follows as it came (the plugin's
// words, or the supervisor's). The reason never stands alone and never in the sentence's place; where a failure came
// with no words, the sentence stands alone.
//
// EVERY SENTENCE IS TRUE IN EVERY CASE. The sign-in and the invite are two calls (hooks/use-sign-in.ts): a call that
// fails keeps what it wrote outside its transaction, so one call that logged in and then accepted could fail with
// the person signed in, and "You were not signed in." was then said to somebody who was.
//
// A FAILED CHECK IS NOT "NO". Whether an account can be created here was read as "it cannot" wherever the check
// failed: "Cannot create account ... you must either be logged in ... or have an active invite", for an invite that
// nobody had read.

/** `can-create-account` failed: said where its answer is needed, with a way to try again. */
export const CHECK_FAILED = "Could not check if you can create an account";
/** `create-account` did not go through. */
export const NOT_CREATED = "The account was not created.";
/** `connect-account` did not go through: nobody was signed in, and the prompt is not finished. */
export const NOT_SIGNED_IN = "You were not signed in.";
/**
 * `accept-invite` did not go through, in the plugin or when its transaction was sent (the page need not tell which):
 * the sign-in before it stands. Said with two presses, "Try again" and "Continue"; the prompt is not finished by itself.
 */
export const NOT_ACCEPTED = "You are signed in. The invite was not accepted.";

/** The reason a call failed with, as it came. "": it came with none. */
export const reasonOf = (failure: unknown): string => {
    const said = typeof failure === "string" ? failure : (failure as { message?: unknown } | null | undefined)?.message;
    return typeof said === "string" ? said.trim() : "";
};

/** The page's sentence, then the reason where there is one: each a line of its own. */
export const linesOf = (sentence: string, failure: unknown): string[] => {
    const reason = reasonOf(failure);
    return reason ? [sentence, reason] : [sentence];
};
