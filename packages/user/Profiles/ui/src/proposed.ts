// A SEND MADE WHILE A SHARED ACCOUNT IS IN USE IS NOT APPLIED: it becomes a proposal that waits for the account's
// approval. The call is then answered as a failure whose message begins with the kind "proposed: " and goes on with
// words fit to show ("Proposed for <account> — waiting for approval"). That is not an error to the person: the page
// says those words calmly and keeps the form as typed. (Where no shared account is in use the kind never arrives.)

const KIND = "proposed: ";

/** The words to show for a call that became a proposal; undefined: it failed for another reason. */
export const proposedWords = (e: unknown): string | undefined => {
    const message = (e as Error)?.message ?? String(e);
    return message.startsWith(KIND) && message.length > KIND.length ? message.slice(KIND.length) : undefined;
};
