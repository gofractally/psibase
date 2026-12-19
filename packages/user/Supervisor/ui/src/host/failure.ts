// A failure with a kind. In a file of its own, importing nothing, so that
// the frame's relay does not load the socket's codec for one line.

/** A failure with a kind: `kind: text` (psibase_client_plugin::failure). */
export const failure = (kind: string, text: string) => `${kind}: ${text}`;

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
