// A failure with a kind. In a file of its own, importing nothing, so that
// the frame's relay does not load the socket's codec for one line.

/** A failure with a kind: `kind: text` (psibase_client_plugin::failure). */
export const failure = (kind: string, text: string) => `${kind}: ${text}`;

/**
 * WHAT A PLUGIN IS ANSWERED WHERE IT IS ONLY ASKED SOMETHING and does what only a press of the person, or a page of
 * its own, has done (../../../DOCK-APPS.md, section 14): a transaction, a use of the person's key, a request to an
 * outside host, a page or a question put before the person. The host's own failure (`host: ...`), in the one
 * sentence, from both places that keep the rule: the host of the client plugins (host.ts `Open.reads`) and the
 * legacy path's calls of this frame's own that only ask (../supervisor.ts `ownReads`).
 */
export const MAY_ONLY_READ = "this call may only read: the dock asked for itself, with no press of the person behind it";

/**
 * A TRANSACTION THAT LEFT FOR THE NODE AND THEN FAILED: its failure carries `sent: true` beside its text, from where
 * that is known (../supervisor.ts `hostSubmit`: a push passed the door) to the host that asked (host.ts `toldOf`:
 * a background transaction that was sent and not applied is told to the person; one refused before it was sent is
 * not). Across a port it is a member of the message (remote.ts `submitted`).
 */
export const wasSent = (error: unknown): boolean => typeof error === "object" && error !== null && (error as { sent?: unknown }).sent === true;
/** `error`, marked as that of a transaction that was sent (`wasSent`); what is not an object cannot carry the mark and is handed back as it is. */
export const markSent = <T>(error: T): T => {
    if (typeof error === "object" && error !== null) {
        try {
            (error as { sent?: boolean }).sent = true;
        } catch {
            /* an error that takes no member: its text still says what it is */
        }
    }
    return error;
};
