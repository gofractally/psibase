// What the page works out itself, as plain code: a name as it is typed,
// what was typed checked before the plugin is asked, the words for what
// became of a send, a time as a person reads it, and a reply's draft.
import { KEY_CHANGED, NO_ACCOUNT, NO_KEY, type Row, SENT } from "@/plugin";

/** The most characters of a subject and of a letter (the plugin's `MAX_SUBJECT`, `MAX_BODY`, in bytes). */
export const MAX_SUBJECT = 200;
export const MAX_BODY = 16 * 1024;
/** The longest a name on a network is. */
export const MAX_TO = 18;

/**
 * WHO IT IS FOR, AS IT IS TYPED: a name on the network is lower-case letters, digits and `-`. The person is never
 * told to fix how they wrote it: capitals are lowered, and what a name cannot have (a space, an `@` in front, a
 * full stop after it) is left out as it is typed or pasted.
 */
export const cleanTo = (typed: string): string =>
    typed
        .toLowerCase()
        .replace(/[^a-z0-9-]/g, "")
        .slice(0, MAX_TO);

export type Draft = { to: string; subject: string; body: string; inReplyTo: string };

export const emptyDraft = (): Draft => ({ to: "", subject: "", body: "", inReplyTo: "" });

const bytes = (text: string): number => new TextEncoder().encode(text).length;

/** Why the draft cannot be sent yet, in words; "": it can. */
export const whyNot = (draft: Draft, me: string): string => {
    if (!draft.to) return "Say who the letter is for.";
    if (draft.to === me) return "A letter goes to somebody else.";
    if (!draft.subject.trim() && !draft.body.trim()) return "Write something first.";
    if (bytes(draft.subject) > MAX_SUBJECT) return "The subject is too long.";
    if (bytes(draft.body) > MAX_BODY) return "The letter is too long: 16,000 characters at most.";
    return "";
};

/** "Re: " once. */
export const replySubject = (subject: string): string => {
    const s = subject.trim();
    return /^re:/i.test(s) ? s : `Re: ${s}`;
};

/** The draft of an answer to a letter of the inbox: to its writer, and it names the letter it answers. */
export const replyTo = (letter: Row): Draft => ({
    to: letter.from,
    subject: replySubject(letter.subject).slice(0, MAX_SUBJECT),
    body: "",
    inReplyTo: letter.id,
});

/** What became of a send, to the person. No word of how it is done. */
export const sentWords = (to: string, state: number): string => {
    switch (state) {
        case SENT:
            return `Sent to ${to}.`;
        case NO_KEY:
            return `${to} cannot get letters yet. They need to use their account on this network once first.`;
        case NO_ACCOUNT:
            return `Nobody here is called ${to}.`;
        case KEY_CHANGED:
            return `${to}'s safety details have changed. Look at the change in your account before you write to them.`;
        default:
            return "The letter was not sent.";
    }
};

export const subjectOf = (letter: Pick<Row, "subject">): string => letter.subject.trim() || "(no subject)";

export const unreadCount = (letters: Row[] | null): number => (letters ?? []).filter((letter) => letter.unread).length;

const ms = (time: number | string): number => Number(time);

/**
 * A time in a list, as mail shows it: today the hour, this year the day, otherwise the date. `zone`: for the
 * tests; a page uses the device's.
 */
export const listTime = (time: number | string, now: number, locale?: string, zone?: string): string => {
    const at = new Date(ms(time));
    // (A letter's time is its writer's word: one that is no time at all is shown as none, and breaks nothing.)
    if (Number.isNaN(at.getTime())) return "";
    const today = new Date(now);
    const day = (d: Date) => new Intl.DateTimeFormat("en-CA", { timeZone: zone, year: "numeric", month: "2-digit", day: "2-digit" }).format(d);
    if (day(at) === day(today)) return new Intl.DateTimeFormat(locale, { timeZone: zone, hour: "numeric", minute: "2-digit" }).format(at);
    if (day(at).slice(0, 4) === day(today).slice(0, 4)) return new Intl.DateTimeFormat(locale, { timeZone: zone, month: "short", day: "numeric" }).format(at);
    return new Intl.DateTimeFormat(locale, { timeZone: zone, year: "numeric", month: "short", day: "numeric" }).format(at);
};

/** A time on a letter's own page: the whole of it. */
export const fullTime = (time: number | string, locale?: string, zone?: string): string =>
    Number.isNaN(new Date(ms(time)).getTime()) ? "" : new Intl.DateTimeFormat(locale, { timeZone: zone, dateStyle: "medium", timeStyle: "short" }).format(new Date(ms(time)));

/**
 * A LETTER'S OWN PLACE in the app: `/l/<id>`, the id's 32 hex digits. A notice of the app's icon leads there (the
 * plugin's `badge`). The id an address asks for, or null: any other address is the app's front.
 */
export const letterAt = (pathname: string): string | null => /^\/l\/([0-9a-f]{32})\/?$/.exec(pathname)?.[1] ?? null;

/** When what is shown was last read, as the mark beside "Not live" says it. */
export const asOf = (readMs: number, now: number, locale?: string, zone?: string): string => `as of ${listTime(readMs, now, locale, zone)}`;
