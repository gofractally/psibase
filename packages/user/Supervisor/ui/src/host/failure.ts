// A failure with a kind. In a file of its own, importing nothing, so that
// the frame's relay does not load the socket's codec for one line.

/** A failure with a kind: `kind: text` (psibase_client_plugin::failure). */
export const failure = (kind: string, text: string) => `${kind}: ${text}`;
