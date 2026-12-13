// ONE LINE OF A THREAD: a message in its bubble (who, what it answers, the
// text, what is attached, when, how far it got, the reactions), or a line
// of the conversation's own (a missed call, a change of a group's members,
// changed safety info).
//
// The text is drawn as the characters it is: nothing in it is a link, a
// picture or an account's name, whatever it looks like.
import { CornerUpLeft, Download, MoreHorizontal, PhoneIncoming, PhoneMissed, PhoneOff, PhoneOutgoing, RotateCw, ShieldAlert, SmilePlus, Trash2 } from "lucide-react";
import { Fragment, memo, useState } from "react";

import { Account } from "@/components/account";
import { blobUrl, useBlobUrl } from "@/hooks/use-blob";
import { useChat } from "@/hooks/use-chat";
import { isPicture } from "@/lib/attachments";
import { clock, lasted, sizeOf } from "@/lib/format";
import { type AttachmentLine, type ChatPlugin, type Hex, type MessageLine, type MessageState, fromHex, ms, why } from "@/plugin";

/** The reactions offered: a small fixed set of plain Unicode characters. */
export const REACTIONS = ["\u{1F44D}", "❤️", "\u{1F602}", "\u{1F62E}", "\u{1F622}", "\u{1F64F}"];

const STATE_WORDS: Record<MessageState, string> = {
    sending: "Sending",
    waiting: "Waiting",
    sent: "Sent",
    delivered: "Delivered",
    read: "Read",
    failed: "Not sent",
};

const bytesOf = (plugin: ChatPlugin, conv: Hex, id: Hex, index: number) => async () => fromHex(await plugin.call("attachment", { conv, id, index }));

const Picture = ({ conv, id, at }: { conv: Hex; id: Hex; at: AttachmentLine }) => {
    const { plugin } = useChat();
    const url = useBlobUrl(bytesOf(plugin, conv, id, at.index), at.mime, `${conv}.${id}.${at.index}`);
    if (url === null) return <span className="file muted">{at.name}: could not be opened</span>;
    return url ? <img className="picture" src={url} alt={at.name} data-testid="attachment-picture" /> : <span className="picture loading" role="img" aria-label={at.name} />;
};

const FileChip = ({ conv, id, at }: { conv: Hex; id: Hex; at: AttachmentLine }) => {
    const { plugin } = useChat();
    const [error, setError] = useState("");
    const save = async () => {
        setError("");
        try {
            const url = blobUrl(await bytesOf(plugin, conv, id, at.index)(), at.mime || "application/octet-stream");
            const link = document.createElement("a");
            link.href = url;
            link.download = at.name;
            link.click();
            setTimeout(() => URL.revokeObjectURL(url), 30_000);
        } catch (e) {
            setError(why(e));
        }
    };
    return (
        <span className="file" data-testid="attachment-file">
            <span className="file-name">{at.name}</span>
            <small className="muted">{sizeOf(at.size)}</small>
            <button type="button" className="icon-btn" aria-label={`Save ${at.name}`} onClick={() => void save()}>
                <Download aria-hidden />
            </button>
            {error && <small role="alert" className="error">{error}</small>}
        </span>
    );
};

/** The accounts a group line is about: the plugin's text, split at spaces and commas. */
const namesIn = (text: string) => text.split(/[\s,]+/).filter(Boolean);

const Accounts = ({ names }: { names: string[] }) => (
    <>
        {names.map((name, i) => (
            <Fragment key={name}>
                {i > 0 && (i === names.length - 1 ? " and " : ", ")}
                <Account name={name} />
            </Fragment>
        ))}
    </>
);

/**
 * WHAT A CALL'S LINE SAYS: what became of it for this account (`note`), and of one that was answered how long it
 * was talked for (`text`: "video" or "voice", a space, the seconds). The line's time is when it rang.
 */
export const callSaid = (line: Pick<MessageLine, "note" | "text" | "mine">): { said: string; missed: boolean } => {
    const [kind, secs] = line.text.split(" ");
    const call = kind === "video" ? "video call" : "call";
    const Call = kind === "video" ? "Video call" : "Call";
    switch (line.note) {
        case "answered":
            return { said: `${Call}, ${lasted(Number(secs) || 0)}`, missed: false };
        case "missed":
            return { said: `Missed ${call}`, missed: true };
        case "declined":
            return { said: `Declined ${call}`, missed: false };
        case "no-answer":
            return { said: `No answer to your ${call}`, missed: false };
        case "busy":
            return { said: `Busy: your ${call} was not taken`, missed: false };
        case "cancelled":
            return { said: `Cancelled ${call}`, missed: false };
        default:
            return { said: Call, missed: false };
    }
};

/** A line of the conversation's own. (What `note` and `text` mean for each kind: ../plugin.ts `MessageLine.note`.) */
const SystemLine = ({ line }: { line: MessageLine }) => {
    const who = line.mine ? "You" : <Account name={line.from} />;
    let said: React.ReactNode;
    if (line.kind === "call") {
        const { said: words, missed } = callSaid(line);
        said = (
            <span data-testid="call-line" data-outcome={line.note}>
                {missed ? <PhoneMissed aria-hidden /> : line.note !== "answered" ? <PhoneOff aria-hidden /> : line.mine ? <PhoneOutgoing aria-hidden /> : <PhoneIncoming aria-hidden />} {words}
            </span>
        );
    }
    else if (line.kind === "safety")
        said = (
            <>
                <ShieldAlert aria-hidden /> The safety info of <Account name={line.from} /> changed
            </>
        );
    else if (line.note === "created") said = <>{who} created the group “{line.text}”</>;
    else if (line.note === "renamed") said = <>{who} named the group “{line.text}”</>;
    else if (line.note === "added") said = <>{who} added <Accounts names={namesIn(line.text)} /></>;
    else if (line.note === "removed") said = <>{who} removed <Accounts names={namesIn(line.text)} /></>;
    else if (line.note === "left") said = <>{who} left the group</>;
    else if (line.note === "picture") said = line.text ? <>{who} changed the group’s picture</> : <>{who} removed the group’s picture</>;
    else said = line.text;
    return (
        <li className="system" data-testid="system-line" data-mid={line.id} data-kind={line.kind}>
            <span>
                {said} <time className="muted">{clock(ms(line.sent_ms))}</time>
            </span>
        </li>
    );
};

export type MessageProps = {
    conv: Hex;
    line: MessageLine;
    /** A group: who wrote each message of somebody else's is said. */
    group: boolean;
    /** A request that was not accepted: the text only; nothing attached is drawn or asked for, and nothing can be done to it. */
    request: boolean;
    onReply: (line: MessageLine) => void;
    onJump: (id: Hex) => void;
    onError: (text: string) => void;
};

export const Message = memo(({ conv, line, group, request, onReply, onJump, onError }: MessageProps) => {
    const { plugin, user } = useChat();
    const [open, setOpen] = useState(false);
    const [who, setWho] = useState(false);
    const [sure, setSure] = useState(false);
    if (line.kind !== "text") return <SystemLine line={line} />;
    const act = (run: Promise<unknown>) => void run.catch((e) => onError(why(e)));
    const react = (emoji: string, on: boolean) => {
        setOpen(false);
        act(plugin.call("react", { conv, target: line.id, emoji, on }));
    };
    return (
        <li className={line.mine ? "msg mine" : "msg"} data-testid="message" data-mid={line.id} data-state={line.mine ? line.state : undefined}>
            <div className="bubble">
                {group && !line.mine && (
                    <span className="from">
                        <Account name={line.from} />
                    </span>
                )}
                {line.reply_to && (
                    <button type="button" className="quote" data-testid="reply-quote" onClick={() => onJump(line.reply_to!)}>
                        <CornerUpLeft aria-hidden /> {line.reply_preview ?? "A message"}
                    </button>
                )}
                {line.text && <p className="text">{line.text}</p>}
                {!request && line.attachments.length > 0 && (
                    <div className="attached">
                        {line.attachments.map((at) => (isPicture(at.mime) ? <Picture key={at.index} conv={conv} id={line.id} at={at} /> : <FileChip key={at.index} conv={conv} id={line.id} at={at} />))}
                    </div>
                )}
                <span className="meta">
                    <time>{clock(ms(line.sent_ms))}</time>
                    {line.mine && (
                        <span className="state" data-testid="state" title={line.note || undefined}>
                            {/* (What waits for somebody to sign in says so itself: "Waiting for @name to sign in. ...") */}
                            {line.state === "waiting" && line.note.startsWith("Waiting") ? line.note : STATE_WORDS[line.state] ?? line.state}
                            {(line.state === "failed" || (line.state === "waiting" && !line.note.startsWith("Waiting"))) && line.note ? `: ${line.note}` : ""}
                        </span>
                    )}
                </span>
                {line.mine && line.state === "failed" && (
                    <button type="button" className="btn retry" data-testid="retry" onClick={() => act(plugin.call("retry", { conv, id: line.id }))}>
                        <RotateCw aria-hidden /> Try again
                    </button>
                )}
            </div>
            {!request && (
                <button type="button" className="icon-btn more" aria-label="Message actions" aria-expanded={open} data-testid="message-more" onClick={() => (setOpen(!open), setSure(false))}>
                    <MoreHorizontal aria-hidden />
                </button>
            )}
            {line.reactions.length > 0 && (
                <div className="reactions" data-testid="reactions">
                    {line.reactions.map((r) => {
                        const mine = r.by.includes(user);
                        return (
                            <button key={r.emoji} type="button" className="reaction" data-testid="reaction" aria-pressed={mine} aria-label={`${r.emoji} ${r.by.length}${mine ? ", yours: remove" : ": add yours"}`} disabled={request} onClick={() => react(r.emoji, !mine)}>
                                <span>{r.emoji}</span> {r.by.length}
                            </button>
                        );
                    })}
                    <button type="button" className="reaction quiet" aria-expanded={who} data-testid="reactions-who" onClick={() => setWho(!who)}>
                        Who
                    </button>
                </div>
            )}
            {who && line.reactions.length > 0 && (
                <ul className="who" data-testid="reactions-by">
                    {line.reactions.map((r) => (
                        <li key={r.emoji}>
                            <span>{r.emoji}</span> <Accounts names={r.by} />
                        </li>
                    ))}
                </ul>
            )}
            {open && (
                <div className="actions" data-testid="message-actions" role="group" aria-label="Message actions">
                    <span className="pick">
                        <SmilePlus aria-hidden />
                        {REACTIONS.map((emoji) => {
                            const mine = line.reactions.some((r) => r.emoji === emoji && r.by.includes(user));
                            return (
                                <button key={emoji} type="button" className="emoji" aria-pressed={mine} aria-label={`React ${emoji}`} onClick={() => react(emoji, !mine)}>
                                    {emoji}
                                </button>
                            );
                        })}
                    </span>
                    <button type="button" className="btn" onClick={() => (setOpen(false), onReply(line))}>
                        <CornerUpLeft aria-hidden /> Reply
                    </button>
                    {sure ? (
                        <button type="button" className="btn danger" onClick={() => (setOpen(false), act(plugin.call("delete_for_me", { conv, id: line.id })))}>
                            <Trash2 aria-hidden /> Delete it on my devices
                        </button>
                    ) : (
                        <button type="button" className="btn" onClick={() => setSure(true)}>
                            <Trash2 aria-hidden /> Delete for me
                        </button>
                    )}
                </div>
            )}
        </li>
    );
});
Message.displayName = "Message";
