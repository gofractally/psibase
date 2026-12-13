// A THREAD: its messages oldest first, the latest open, with what can be done to it and the ways to answer.
import { Archive, ArrowLeft, ChevronDown, Forward, Inbox, Mail as MailIcon, OctagonAlert, Paperclip, Reply, ReplyAll, Star, Timer, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Face } from "@/components/face";
import { fullTime, listTime, sizeOf } from "@/lib/format";
import { typing } from "@/pages/list";
import { type MessageView, type ThreadView, ms, why } from "@/plugin";
import { useMail } from "@/use-mail";

/** The text of a message: what was quoted from an earlier one is drawn apart from what was written. */
const Body = ({ text }: { text: string }) => {
    const blocks: { quoted: boolean; lines: string[] }[] = [];
    for (const line of text.split("\n")) {
        const quoted = line.startsWith(">");
        const last = blocks[blocks.length - 1];
        if (last && last.quoted === quoted) last.lines.push(quoted ? line.replace(/^> ?/, "") : line);
        else blocks.push({ quoted, lines: [quoted ? line.replace(/^> ?/, "") : line] });
    }
    return (
        <div className="body">
            {blocks.map((block, n) =>
                block.quoted ? (
                    <blockquote key={n}>{block.lines.join("\n")}</blockquote>
                ) : (
                    <p key={n}>{block.lines.join("\n")}</p>
                ),
            )}
        </div>
    );
};

const Message = ({ message, open, onToggle, me }: { message: MessageView; open: boolean; onToggle: () => void; me: string }) => {
    const { plugin, go, run, say, route } = useMail();
    const folder = route.at === "thread" ? route.folder : "inbox";
    const shown = (account: string) => (account === me ? "me" : account);
    const download = (index: number, name: string, mime: string) =>
        void plugin.call("attachment", { id: message.id, index }).then(
            (hex) => {
                const bytes = new Uint8Array(hex.length / 2);
                for (let i = 0; i < bytes.length; ++i) bytes[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
                const link = document.createElement("a");
                link.href = URL.createObjectURL(new Blob([bytes], { type: mime || "application/octet-stream" }));
                link.download = name;
                link.click();
                setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
            },
            (error) => say(why(error)),
        );
    if (message.draft)
        return (
            <article className="message draft" data-message={message.id}>
                <button type="button" className="head" onClick={() => go({ at: "compose", draft: message.id, reply: "", how: "reply", folder, to: "" })}>
                    <Face account={me} size={36} />
                    <span className="from">
                        <em className="draft">Draft</em>
                        <small>{message.body.trim().split("\n")[0] || "Nothing written yet"}</small>
                    </span>
                    <span className="continue">Continue writing</span>
                </button>
            </article>
        );
    return (
        <article className={`message${open ? " open" : ""}`} data-message={message.id} data-state={message.state}>
            <button type="button" className="head" aria-expanded={open} onClick={onToggle}>
                <Face account={message.from} avatar={message.from_avatar} size={36} />
                <span className="from">
                    <b>{message.mine ? "me" : message.from_name || message.from}</b>
                    {!message.mine && message.from_name && <small className="account"> {message.from}</small>}
                    <small>{open ? `to ${[...message.to, ...message.cc].map(shown).join(", ")}${message.bcc.length ? `, blind copy to ${message.bcc.join(", ")}` : ""}` : message.body.trim().split("\n")[0]}</small>
                </span>
                <time title={fullTime(ms(message.sent_ms))}>{open ? fullTime(ms(message.sent_ms)) : listTime(ms(message.sent_ms))}</time>
            </button>
            {open && (
                <>
                    {(message.state === "waiting" || message.state === "failed" || message.note) && (
                        <p className={`note ${message.state}`} role="status">
                            {message.state === "failed" && "Not sent. "}
                            {message.note}
                            {(message.state === "waiting" || message.state === "failed") && (
                                <button type="button" className="quiet" onClick={() => void run(plugin.call("retry", { id: message.id }))}>
                                    Try again
                                </button>
                            )}
                        </p>
                    )}
                    <Body text={message.body} />
                    {message.attachments.length > 0 && (
                        <ul className="files">
                            {message.attachments.map((file) => (
                                <li key={file.index}>
                                    <button type="button" onClick={() => download(file.index, file.name, file.mime)}>
                                        <Paperclip size={16} />
                                        <span>{file.name}</span>
                                        <small>{sizeOf(ms(file.size))}</small>
                                    </button>
                                </li>
                            ))}
                        </ul>
                    )}
                    <p className="fate">
                        <Timer size={14} /> Disappears {fullTime(message.expires_s * 1000)}
                        {message.delete_s > 0 && message.delete_s < message.expires_s && ` · your own timer deletes it ${fullTime(message.delete_s * 1000)}`}
                    </p>
                    <footer>
                        <button type="button" className="quiet" onClick={() => go({ at: "compose", draft: "", reply: message.id, how: "reply", folder, to: "" })}>
                            <Reply size={16} /> Reply
                        </button>
                        {message.to.length + message.cc.length > 1 && (
                            <button type="button" className="quiet" onClick={() => go({ at: "compose", draft: "", reply: message.id, how: "all", folder, to: "" })}>
                                <ReplyAll size={16} /> Reply to all
                            </button>
                        )}
                        <button type="button" className="quiet" onClick={() => go({ at: "compose", draft: "", reply: message.id, how: "forward", folder, to: "" })}>
                            <Forward size={16} /> Forward
                        </button>
                        <button type="button" className={`icon star${message.starred ? " lit" : ""}`} aria-label={message.starred ? "Remove the star" : "Star"} aria-pressed={message.starred} onClick={() => void run(plugin.call("mark", { ids: [message.id], what: message.starred ? "unstar" : "star", threads: false }))}>
                            <Star size={18} fill={message.starred ? "currentColor" : "none"} />
                        </button>
                    </footer>
                </>
            )}
        </article>
    );
};

export const Thread = () => {
    const { plugin, route, go, version, run, user, folders } = useMail();
    const thread = route.at === "thread" ? route.thread : "";
    const folder = route.at === "thread" ? route.folder : "inbox";
    const query = route.at === "thread" ? route.query : "";
    const [view, setView] = useState<ThreadView | null>(null);
    const [open, setOpen] = useState<Set<string>>(new Set());
    const [labelling, setLabelling] = useState(false);
    const seen = useRef("");
    const back = () => go({ at: "list", folder, query });

    useEffect(() => {
        let shown = true;
        void plugin.call("thread", { thread }).then(
            (next) => {
                if (!shown) return;
                setView(next);
                // Opening a thread reads it: once for each time it is opened, not again when it is marked unread from here.
                if (seen.current !== thread) {
                    seen.current = thread;
                    const real = next.messages.filter((m) => !m.draft);
                    setOpen(new Set([...real.filter((m) => !m.read).map((m) => m.id), ...real.slice(-1).map((m) => m.id)]));
                    const unread = real.filter((m) => !m.read && !m.mine).map((m) => m.id);
                    if (unread.length) void plugin.call("mark", { ids: unread, what: "read", threads: false }).catch(() => undefined);
                }
            },
            () => undefined,
        );
        return () => {
            shown = false;
        };
    }, [plugin, thread, version]);

    const real = view?.messages.filter((m) => !m.draft) ?? [];
    const last = real[real.length - 1];
    const place = last?.place ?? "inbox";
    const mark = (what: string, done: string, leave = true) => void run(plugin.call("mark", { ids: [thread], what, threads: true }), done).then((ok) => ok && leave && back());

    const keys = useRef<(event: KeyboardEvent) => void>(() => undefined);
    keys.current = (event) => {
        if (typing(event)) return;
        const did = () => event.preventDefault();
        if (event.key === "u" || event.key === "Escape") return did(), back();
        if (!last) return;
        if (event.key === "r") return did(), go({ at: "compose", draft: "", reply: last.id, how: "reply", folder, to: "" });
        if (event.key === "a") return did(), go({ at: "compose", draft: "", reply: last.id, how: "all", folder, to: "" });
        if (event.key === "f") return did(), go({ at: "compose", draft: "", reply: last.id, how: "forward", folder, to: "" });
        if (event.key === "e") return did(), mark("archive", "Archived");
        if (event.key === "#") return did(), mark("trash", "Moved to the trash");
        if (event.key === "U") return did(), mark("unread", "Marked as unread");
    };
    useEffect(() => {
        const heard = (event: KeyboardEvent) => keys.current(event);
        window.addEventListener("keydown", heard);
        return () => window.removeEventListener("keydown", heard);
    }, []);

    if (!view) return <section className="thread" aria-busy />;
    return (
        <section className="thread" aria-label={view.subject} data-thread={thread}>
            <header className="tools" role="toolbar">
                <button type="button" className="icon" aria-label="Back to the list" onClick={back}>
                    <ArrowLeft size={20} />
                </button>
                <span className="grow" />
                {place === "trash" || place === "spam" ? (
                    <>
                        <button type="button" className="quiet" onClick={() => mark(place === "spam" ? "not-spam" : "inbox", "Moved back")}>
                            <Inbox size={18} /> {place === "spam" ? "Not spam" : "Move back"}
                        </button>
                        <button type="button" className="icon" title="Delete for good" aria-label="Delete for good" onClick={() => mark("delete", "Deleted for good")}>
                            <Trash2 size={18} />
                        </button>
                    </>
                ) : (
                    <>
                        {place === "archive" ? (
                            <button type="button" className="icon" title="Move to the inbox" aria-label="Move to the inbox" onClick={() => mark("inbox", "Moved to the inbox", false)}>
                                <Inbox size={18} />
                            </button>
                        ) : (
                            <button type="button" className="icon" title="Archive" aria-label="Archive" onClick={() => mark("archive", "Archived")}>
                                <Archive size={18} />
                            </button>
                        )}
                        <button type="button" className="icon" title="Move to the trash" aria-label="Move to the trash" onClick={() => mark("trash", "Moved to the trash")}>
                            <Trash2 size={18} />
                        </button>
                        <button type="button" className="icon" title="Spam" aria-label="Spam" onClick={() => mark("spam", "Marked as spam")}>
                            <OctagonAlert size={18} />
                        </button>
                    </>
                )}
                <button type="button" className="icon" title="Mark as unread" aria-label="Mark as unread" onClick={() => mark("unread", "Marked as unread")}>
                    <MailIcon size={18} />
                </button>
                <span className="pop">
                    <button type="button" className="icon" title="Labels" aria-label="Labels" aria-expanded={labelling} onClick={() => setLabelling(!labelling)}>
                        <ChevronDown size={18} />
                    </button>
                    {labelling && (
                        <ul className="menu-list right" role="menu">
                            {folders.filter((f) => f.label).length === 0 && <li className="none">No labels yet: make one in the list of folders.</li>}
                            {folders
                                .filter((f) => f.label)
                                .map((f) => {
                                    const has = view.labels.includes(f.name);
                                    return (
                                        <li key={f.id}>
                                            <button type="button" role="menuitemcheckbox" aria-checked={has} onClick={() => (setLabelling(false), void run(plugin.call("label", { ids: [thread], label: f.name, on: !has, threads: true })))}>
                                                {has ? "✓ " : ""}
                                                {f.name}
                                            </button>
                                        </li>
                                    );
                                })}
                        </ul>
                    )}
                </span>
            </header>
            <h1>
                {view.subject || "(no subject)"}
                {view.labels.map((label) => (
                    <i key={label} className="label">
                        {label}
                    </i>
                ))}
            </h1>
            {view.messages.length === 0 && <p className="empty">This mail is gone: it passed the date its sender gave it, or it was deleted.</p>}
            {view.messages.map((message) => (
                <Message
                    key={message.id}
                    message={message}
                    me={user}
                    open={open.has(message.id)}
                    onToggle={() => {
                        const next = new Set(open);
                        if (!next.delete(message.id)) next.add(message.id);
                        setOpen(next);
                    }}
                />
            ))}
        </section>
    );
};
