// THE PAGE: the letters written to the account, the ones it wrote, one
// letter, and writing one. A view of the plugin and of nothing else: it
// seals nothing and signs nothing. ONE PRESS ON SEND is the only thing here
// that makes the plugin send; opening a letter is kept on the device.
//
// Everything the page is given comes through `App`'s properties, so that
// the tests draw the same page over a plugin of their own.
//
// A letter's text is put in the page AS TEXT (a text node): nothing a
// stranger wrote is ever rendered as markup.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import { type Draft, MAX_BODY, MAX_SUBJECT, cleanTo, emptyDraft, fullTime, letterAt, listTime, replyTo, sentWords, subjectOf, unreadCount, whyNot } from "@/lib";
import { type MailPlugin, type Message, SENT } from "@/plugin";

import { leaveField, quietProps } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";

export type Folder = "inbox" | "sent";

export type AppProps = {
    plugin: MailPlugin;
    /** Periodic work that stops while the page is not shown (common-lib `dock.every`). Returns how to stop. */
    every: (ms: number, work: () => unknown) => () => void;
    /** The time now: the tests give their own. */
    now?: () => number;
    /** The path the page was opened at (`location.pathname`): a letter's own place opens that letter (`letterAt`). */
    place?: string;
};

/** How often the inbox is read again while the page is shown. */
export const CHECK_MS = 60_000;

/** The words of the field that says who a letter is for: an example, never a description (common-lib `quiet-field`). */
export const TO_WORDS = { example: "alice", label: "To" } as const;
const SUBJECT_WORDS = { example: "", label: "Subject" } as const;

/** What went wrong, for the person; how, behind "Details". */
type Trouble = { words: string; details: string };

const troubleOf = (words: string, error: unknown): Trouble => ({ words, details: error instanceof Error ? error.message : String(error) });

const TroubleLine = ({ trouble }: { trouble: Trouble }) => (
    <div className="trouble" role="alert">
        <p>{trouble.words}</p>
        {trouble.details && (
            <details>
                <summary>Details</summary>
                <p>{trouble.details}</p>
            </details>
        )}
    </div>
);

const Row = ({ letter, folder, open, now, onOpen }: { letter: Message; folder: Folder; open: boolean; now: number; onOpen: () => void }) => (
    <li>
        <button type="button" className="row" data-letter={letter.id} data-unread={letter.unread || undefined} aria-current={open || undefined} onClick={onOpen}>
            <span className="who">
                {letter.unread && <span className="dot" aria-label="Not read yet" />}
                {folder === "inbox" ? letter.from : `To: ${letter.to}`}
            </span>
            <time className="when">{listTime(letter.time_ms, now)}</time>
            <span className="subject">{subjectOf(letter)}</span>
            <span className="first">{letter.first_line}</span>
        </button>
    </li>
);

const Compose = ({
    draft,
    me,
    sending,
    trouble,
    onChange,
    onSend,
    onDiscard,
}: {
    draft: Draft;
    me: string;
    sending: boolean;
    trouble: Trouble | null;
    onChange: (draft: Draft) => void;
    onSend: () => void;
    onDiscard: () => void;
}) => {
    const why = whyNot(draft, me);
    return (
        <section className="compose" aria-label={draft.inReplyTo ? "Reply" : "New letter"}>
            <header className="bar">
                <h2>{draft.inReplyTo ? "Reply" : "New letter"}</h2>
                <button type="button" className="plain" onClick={onDiscard} disabled={sending}>
                    Discard
                </button>
            </header>
            {/* (No <form>: a password manager reads a form with one text field and a button as a sign-in.) */}
            <label className="field">
                <span>To</span>
                <input
                    className="to"
                    value={draft.to}
                    disabled={sending}
                    // The person is never asked to fix how a name is written: it is made one as it is typed.
                    onChange={(event) => onChange({ ...draft, to: cleanTo(event.target.value) })}
                    {...quietProps(TO_WORDS)}
                />
            </label>
            <label className="field">
                <span>Subject</span>
                <input className="subject" value={draft.subject} maxLength={MAX_SUBJECT} disabled={sending} onChange={(event) => onChange({ ...draft, subject: event.target.value.replace(/[\r\n]/g, " ") })} {...quietProps(SUBJECT_WORDS)} />
            </label>
            <textarea className="text" aria-label="Letter" value={draft.body} maxLength={MAX_BODY} disabled={sending} autoComplete="off" data-form-type="other" onChange={(event) => onChange({ ...draft, body: event.target.value })} />
            {trouble && <TroubleLine trouble={trouble} />}
            <footer className="send">
                <button type="button" className="primary" onClick={onSend} disabled={sending || !!why}>
                    {sending ? "Sending…" : "Send"}
                </button>
                <p className="note">{why || `Sealed: only you and ${draft.to} can read it.`}</p>
            </footer>
        </section>
    );
};

const Letter = ({ letter, folder, onBack, onReply }: { letter: Message; folder: Folder; onBack: () => void; onReply: () => void }) => (
    <article className="letter" data-letter={letter.id}>
        <header className="bar">
            <button type="button" className="plain back" onClick={onBack}>
                Back
            </button>
            {folder === "inbox" && (
                <button type="button" className="primary" onClick={onReply}>
                    Reply
                </button>
            )}
        </header>
        <h1>{subjectOf(letter)}</h1>
        <p className="meta">
            <span className="who">{folder === "inbox" ? `From ${letter.from}` : `To ${letter.to}`}</span>
            <time>{fullTime(letter.time_ms)}</time>
        </p>
        {/* THE TEXT, AS TEXT: a text node in a block that keeps its lines. */}
        <div className="body">{letter.body}</div>
    </article>
);

const Mailbox = ({ plugin, user, every, now, asked }: { plugin: MailPlugin; user: string; every: AppProps["every"]; now: () => number; asked: string | null }) => {
    const [folder, setFolder] = useState<Folder>("inbox");
    const [inbox, setInbox] = useState<Message[] | null>(null);
    const [unopened, setUnopened] = useState(0);
    const [sent, setSent] = useState<Message[] | null>(null);
    const [open, setOpen] = useState<string | null>(null);
    const [draft, setDraft] = useState<Draft | null>(null);
    const [sending, setSending] = useState(false);
    const [said, setSaid] = useState("");
    const [trouble, setTrouble] = useState<Trouble | null>(null);
    const [sendTrouble, setSendTrouble] = useState<Trouble | null>(null);
    const [checking, setChecking] = useState(false);
    /** One send at a time, whatever is pressed: kept outside what is drawn, so that two presses in one turn are one. */
    const busy = useRef(false);
    /** The letter the address asks for, until the inbox was read once: it is opened then, or it is not there. */
    const toOpen = useRef(asked);

    const readInbox = useCallback(async () => {
        setChecking(true);
        try {
            const answer = await plugin.call("inbox", {});
            setInbox(answer.letters);
            setUnopened(answer.unopened);
            setTrouble(null);
        } catch (error) {
            setInbox((held) => held ?? []);
            setTrouble(troubleOf("Your letters could not be read just now.", error));
        } finally {
            setChecking(false);
        }
    }, [plugin]);
    const readSent = useCallback(async () => {
        try {
            setSent(await plugin.call("sent", {}));
        } catch (error) {
            setSent((held) => held ?? []);
            setTrouble(troubleOf("The letters you sent could not be read just now.", error));
        }
    }, [plugin]);

    // The inbox: as the page opens, and again while it is shown. Nothing is signed for it.
    useEffect(() => {
        void readInbox();
        return every(CHECK_MS, readInbox);
    }, [readInbox, every]);
    useEffect(() => {
        if (folder === "sent") void readSent();
    }, [folder, readSent]);

    const letters = folder === "inbox" ? inbox : sent;
    const shown = open ? ((letters ?? []).find((letter) => letter.id === open) ?? null) : null;

    const openLetter = (letter: Message) => {
        leaveField();
        setDraft(null);
        setSaid("");
        setOpen(letter.id);
        if (folder === "inbox" && letter.unread) {
            // OPENING IS KEPT ON THE DEVICE: the plugin writes its own table, and nothing is sent or signed.
            setInbox((held) => (held ?? []).map((other) => (other.id === letter.id ? { ...other, unread: false } : other)));
            void plugin.call("mark_read", { id: letter.id }).catch(() => undefined);
        }
    };
    // THE LETTER THE ADDRESS ASKS FOR (a notice of the app's icon was pressed): opened as a press on its row opens
    // it, once, when the inbox was first read. Not among the account's letters: the list, and nothing is said.
    useEffect(() => {
        if (!inbox || !toOpen.current) return;
        const letter = inbox.find((other) => other.id === toOpen.current);
        toOpen.current = null;
        if (letter) openLetter(letter);
        // (At the inbox's first read only: what opens a letter is not a reason to look again.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [inbox]);
    const compose = (start: Draft) => {
        leaveField();
        setSaid("");
        setSendTrouble(null);
        setDraft(start);
    };
    const send = async () => {
        if (!draft || busy.current || whyNot(draft, user)) return;
        busy.current = true;
        setSending(true);
        setSendTrouble(null);
        try {
            const answer = await plugin.call("send", { to: draft.to, subject: draft.subject.trim(), body: draft.body, in_reply_to: draft.inReplyTo });
            if (answer.state === SENT) {
                leaveField();
                setDraft(null);
                setSaid(sentWords(draft.to, answer.state));
                if (folder === "sent" || sent) void readSent();
            } else setSendTrouble({ words: sentWords(draft.to, answer.state), details: "" });
        } catch (error) {
            setSendTrouble(troubleOf("The letter was not sent. Nothing was lost: try again.", error));
        } finally {
            busy.current = false;
            setSending(false);
        }
    };
    const choose = (next: Folder) => {
        leaveField();
        setFolder(next);
        setOpen(null);
        setDraft(null);
        setSaid("");
    };

    const unread = unreadCount(inbox);
    const view = draft ? "compose" : shown ? "letter" : "list";
    const at = now();
    return (
        <div className="mail" data-view={view} data-folder={folder}>
            <nav className="side" aria-label="Mail">
                <button type="button" className="primary compose-button" onClick={() => compose(emptyDraft())}>
                    Compose
                </button>
                <button type="button" className="folder" aria-current={folder === "inbox" || undefined} onClick={() => choose("inbox")}>
                    <span>Inbox</span>
                    {unread > 0 && (
                        <span className="count" aria-label={`${unread} not read`}>
                            {unread}
                        </span>
                    )}
                </button>
                <button type="button" className="folder" aria-current={folder === "sent" || undefined} onClick={() => choose("sent")}>
                    <span>Sent</span>
                </button>
            </nav>
            <section className="list" aria-label={folder === "inbox" ? "Inbox" : "Sent"}>
                <header className="bar">
                    <h2>{folder === "inbox" ? "Inbox" : "Sent"}</h2>
                    {folder === "inbox" && (
                        <button type="button" className="plain" onClick={() => void readInbox()} disabled={checking}>
                            {checking ? "Checking…" : "Check"}
                        </button>
                    )}
                </header>
                {said && (
                    <p className="said" role="status">
                        {said}
                    </p>
                )}
                {trouble && <TroubleLine trouble={trouble} />}
                {letters === null ? (
                    <p className="empty">Opening your letters…</p>
                ) : letters.length === 0 ? (
                    <div className="empty">
                        <p>{folder === "inbox" ? "No letters yet." : "You have not sent a letter yet."}</p>
                        <p className="note">{folder === "inbox" ? "When somebody writes to you, their letter shows up here." : "Press Compose to write one."}</p>
                    </div>
                ) : (
                    <ul className="rows">
                        {letters.map((letter) => (
                            <Row key={`${letter.from}.${letter.id}`} letter={letter} folder={folder} open={letter.id === open} now={at} onOpen={() => openLetter(letter)} />
                        ))}
                    </ul>
                )}
                {folder === "inbox" && unopened > 0 && <p className="note unopened">{unopened === 1 ? "1 letter could not be opened on this device." : `${unopened} letters could not be opened on this device.`}</p>}
            </section>
            <main className="pane">
                {draft ? (
                    <Compose draft={draft} me={user} sending={sending} trouble={sendTrouble} onChange={setDraft} onSend={() => void send()} onDiscard={() => setDraft(null)} />
                ) : shown ? (
                    <Letter letter={shown} folder={folder} onBack={() => setOpen(null)} onReply={() => compose(replyTo(shown))} />
                ) : (
                    <p className="empty nothing">Choose a letter to read it.</p>
                )}
            </main>
        </div>
    );
};

export const App = ({ plugin, every, now = Date.now, place = "" }: AppProps) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);
    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;
    if (user === undefined) return <p className="empty starting">Opening Mail…</p>;
    // (Signing in is Home's, in Home's bar: this page has no sign-in of its own, and no button for one.)
    if (!user) return <p className="empty signed-out">Sign in to read your letters.</p>;
    // (Everything below is drawn again from nothing for another account or session: what was read is void.)
    return <Mailbox key={`${user}.${state.session}`} plugin={plugin} user={user} every={every} now={now} asked={letterAt(place)} />;
};
