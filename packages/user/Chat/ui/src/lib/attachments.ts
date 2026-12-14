// WHAT MAY BE ATTACHED (../../../DESIGN.md, "Attachment caps (step 1)").
//
// A whole sealed message is at most 256 KiB over a direct channel and
// 16 KiB in the mailbox. The plugin is the one that seals and the one that
// refuses; the page refuses first what cannot fit at all, with a sentence,
// and says when a message will wait for the other side to be online. Larger
// files are a later step (Files).

/** The most a sealed message may be over a direct channel. */
export const MESSAGE_CAP = 256 * 1024;
/** The most a sealed message may be in the mailbox (the other side offline). */
export const MAILBOX_CAP = 16 * 1024;
/** The most one attachment may be, and so the most the attachments of one message may be together (chat-core `wire::MAX_ATTACHMENT_BYTES`): what is left of the 256 KiB is the envelope's and the text's. */
export const ATTACHMENT_CAP = 250 * 1024;
/** The most attachments of one message (chat-core `wire::MAX_ATTACHMENTS`). */
export const ATTACHMENT_COUNT = 8;
/** The most a message's text may be, in bytes (chat-core `wire::MAX_TEXT`). */
export const TEXT_CAP = 8000;
/** Above this a message cannot go by the mailbox: it waits for a direct channel. */
export const OFFLINE_CAP = MAILBOX_CAP - 2 * 1024;

export const CAP_WORDS = "Pictures and files: up to 250 KB a message. Above 14 KB a message is delivered when the other side is online.";

export type Picked = { name: string; mime: string; bytes: Uint8Array };

/** Why `file` cannot be added to what is already picked; null: it can. */
export const refusal = (file: { name: string; size: number }, picked: { bytes: { length: number } }[]): string | null => {
    const had = picked.reduce((n, p) => n + p.bytes.length, 0);
    if (file.size > ATTACHMENT_CAP) return `"${file.name}" is too large to send: a message can carry at most 250 KB of pictures and files. Larger files are not supported yet.`;
    if (had + file.size > ATTACHMENT_CAP) return `"${file.name}" does not fit: together the attachments of one message can be at most 250 KB.`;
    if (picked.length >= ATTACHMENT_COUNT) return `"${file.name}" was left out: a message can carry at most ${ATTACHMENT_COUNT} attachments.`;
    return null;
};

/** The kinds of picture drawn in the thread (as an `<img>` of the bytes); anything else is a file to save. */
export const isPicture = (mime: string) => /^image\/(png|jpeg|gif|webp)$/.test(mime);
