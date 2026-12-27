// WHAT THE PROMPT SAYS WHERE A CALL OF ITS PLUGIN DID NOT GO THROUGH.
//
// A call that did not go through is rejected with an error: the plugin's own (host:login-prompt/api:
// `create-account` and `connect-account` each have a `result`), or the supervisor's, for a call it could not make.
// ONE FACT, SAID ONCE: the page says in its own sentence what did not happen, and the reason follows as it came (the
// plugin's words, or the supervisor's). The reason never stands alone and never in the sentence's place; where a
// failure came with no words, the sentence stands alone.
//
// EVERY SENTENCE IS TRUE IN EVERY CASE. The sign-in is one call (hooks/use-sign-in.ts): where it failed, nobody was
// signed in.
//
// A FAILED CHECK IS NOT "NO". Whether an account can be created here was read as "it cannot" wherever the check
// failed: "Cannot create account" was said for a check that had given no answer.

/** `can-create-account` did not go through: said where its answer is needed, with a way to try again. */
export const CHECK_FAILED = "Could not check if you can create an account";
/** `create-account` did not go through. */
export const NOT_CREATED = "The account was not created.";
/** `connect-account` did not go through: nobody was signed in, and the prompt is not finished. */
export const NOT_SIGNED_IN = "You were not signed in.";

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
