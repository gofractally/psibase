// WRITING A MESSAGE: who it is for, a subject, the text, when it disappears. Kept as a draft while it is written.
import { ArrowLeft, Paperclip, Send, Timer, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Editor } from "@/components/editor";
import { LineField } from "@/components/fields";
import { PeopleField } from "@/components/people-field";
import { sizeOf, span } from "@/lib/format";
import { type Compose as Draft, type FailureKind, kindOf, ms, toHex, why } from "@/plugin";
import { useMail } from "@/use-mail";

const BLANK: Draft = { draft: "", to: [], cc: [], bcc: [], subject: "", body: "", in_reply_to: "", ttl_s: 0, attachments: [] };
const SPANS = [3600, 86400, 7 * 86400, 30 * 86400, 365 * 86400];
/** The most one file may be, for now: what one call of the plugin takes. */
const MAX_FILE = 4 * 1024 * 1024;


export const Compose = () => {
    const { plugin, route, go, say, settings, openFiles } = useMail();
    const from = route.at === "compose" ? route : { draft: "", reply: "", how: "reply" as const, folder: "inbox", to: "" };
    const [message, setMessage] = useState<Draft | null>(null);
    const [copies, setCopies] = useState(false);
    const [bad, setBad] = useState<Record<string, string>>({});
    const [sending, setSending] = useState(false);
    const [attaching, setAttaching] = useState("");
    const [short, setShort] = useState<{ kind: FailureKind; words: string; waiting: File[] } | null>(null);
    const [error, setError] = useState("");
    const dirty = useRef(false);
    const latest = useRef<Draft | null>(null);
    const saving = useRef<Promise<string> | null>(null);
    const files = useRef<HTMLInputElement>(null);
    const done = useRef(false);

    useEffect(() => {
        let shown = true;
        const signed = (draft: Draft): Draft => (settings.signature.trim() ? { ...draft, body: `${draft.body.startsWith("\n") ? "" : "\n\n"}-- \n${settings.signature.trim()}${draft.body}` } : draft);
        const start: Promise<Draft> = from.draft
            ? plugin.call("draft", { id: from.draft })
            : from.reply
              ? plugin.call("answer", { id: from.reply, how: from.how }).then(signed)
              : Promise.resolve(signed({ ...BLANK, to: from.to ? [from.to] : [] }));
        void start.then(
            (draft) => {
                if (!shown) return;
                latest.current = draft;
                setMessage(draft);
                setCopies(draft.cc.length + draft.bcc.length > 0);
            },
            (failure) => shown && setError(why(failure)),
        );
        return () => {
            shown = false;
        };
        // (What is being written is read once, when the page arrives here.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [plugin, from.draft, from.reply, from.how]);

    /** Keeps what is written as a draft; resolves with the draft's id. One at a time. */
    const save = useCallback(async (): Promise<string> => {
        if (saving.current) await saving.current.catch(() => "");
        const now = latest.current;
        if (!now || done.current) return now?.draft ?? "";
        if (!dirty.current) return now.draft;
        dirty.current = false;
        saving.current = plugin.call("save_draft", { message: now }).then((id) => {
            if (latest.current) latest.current = { ...latest.current, draft: id };
            setMessage((m) => (m ? { ...m, draft: id } : m));
            return id;
        });
        return saving.current;
    }, [plugin]);

    const change = (part: Partial<Draft>) => {
        if (!message) return;
        const next = { ...(latest.current ?? message), ...part };
        latest.current = next;
        dirty.current = true;
        setMessage(next);
        setError("");
    };
    useEffect(() => {
        if (!message || !dirty.current) return;
        const timer = setTimeout(() => void save().catch(() => undefined), 1200);
        return () => clearTimeout(timer);
    }, [message, save]);
    // WHO IT IS FOR is told to the plugin while it is written: where they are here too, a direct connection is
    // made meanwhile and the message goes with no transaction. Nothing is spent on it.
    const readers = message ? [...message.to, ...message.cc, ...message.bcc].join(" ") : "";
    const [direct, setDirect] = useState(false);
    useEffect(() => {
        setDirect(false);
        if (!readers) return;
        const names = readers.split(" ");
        let shown = true;
        const look = () =>
            void plugin.call("channels", {}).then(
                (channels) => shown && setDirect(names.every((name) => channels.some((channel) => channel.verified && channel.account === name.split("@")[0]))),
                () => undefined,
            );
        const tell = () => void plugin.call("expect", { accounts: names }).then(look, () => undefined);
        const first = setTimeout(tell, 300);
        const again = setInterval(tell, 20_000);
        const watch = setInterval(look, 1500);
        return () => {
            shown = false;
            clearTimeout(first);
            clearInterval(again);
            clearInterval(watch);
        };
    }, [plugin, readers]);
    // Leaving keeps what was written.
    useEffect(() => () => void (dirty.current && !done.current && save().catch(() => undefined)), [save]);

    const back = () => (from.reply && message?.in_reply_to ? window.history.back() : go({ at: "list", folder: from.folder, query: "" }));
    const send = async () => {
        if (!message || sending) return;
        setSending(true);
        setError("");
        try {
            if (saving.current) await saving.current.catch(() => "");
            done.current = true;
            const sent = await plugin.call("send", { message: latest.current ?? message });
            if (sent.refused.length) {
                done.current = false;
                setBad(Object.fromEntries(sent.refused.map((r) => [r.address, r.why])));
                setCopies(true);
                return;
            }
            say(sent.state === "waiting" ? sent.note : sent.state === "failed" ? `Not sent: ${sent.note}` : sent.state === "sending" ? "Sending directly" : "Sent");
            back();
        } catch (failure) {
            done.current = false;
            setError(why(failure));
        } finally {
            setSending(false);
        }
    };
    const discard = async () => {
        done.current = true;
        const id = latest.current?.draft || (saving.current ? await saving.current.catch(() => "") : "");
        if (id) await plugin.call("discard_draft", { id }).catch(() => undefined);
        say("Draft discarded");
        back();
    };
    // A file that could not be kept because of the room in the person's Files stays here, so that the same
    // file goes again with one press once there is room (or once Files' question is answered).
    const attach = async (list: File[]) => {
        setError("");
        setShort(null);
        for (const [n, file] of list.entries()) {
            if (file.size > MAX_FILE) {
                setError(`${file.name} is ${sizeOf(file.size)}: a file can be at most ${sizeOf(MAX_FILE)} for now.`);
                continue;
            }
            setAttaching(file.name);
            try {
                const attached = await plugin.call("attach", { name: file.name, mime: file.type, bytes: toHex(new Uint8Array(await file.arrayBuffer())) });
                change({ attachments: [...(latest.current?.attachments ?? []), attached] });
            } catch (failure) {
                const kind = kindOf(failure);
                if (kind) {
                    setShort({ kind, words: why(failure), waiting: list.slice(n) });
                    break;
                }
                setError(why(failure));
            }
        }
        setAttaching("");
        if (files.current) files.current.value = "";
    };

    if (!message)
        return (
            <section className="compose" aria-busy>
                {error && <p className="note failed">{error}</p>}
            </section>
        );
    const usual = span(settings.ttl_s);
    return (
        <section className="compose" aria-label="New message">
            <header className="tools">
                <button type="button" className="icon" aria-label="Close: what you wrote is kept as a draft" onClick={back}>
                    <ArrowLeft size={20} />
                </button>
                <h1>{from.reply ? (from.how === "forward" ? "Forward" : "Reply") : "New message"}</h1>
                <span className="grow" />
                <button type="button" className="icon" title="Discard" aria-label="Discard this draft" onClick={() => void discard()}>
                    <Trash2 size={18} />
                </button>
                <button type="button" className="primary" onClick={() => void send()} disabled={sending || !!attaching}>
                    <Send size={16} /> {sending ? "Sending…" : "Send"}
                </button>
            </header>
            <div className="sheet">
                <div className="row">
                    <PeopleField plugin={plugin} label="To" value={message.to} onChange={(to) => change({ to })} bad={bad} autoFocus={!from.reply || from.how === "forward"} />
                    {!copies && (
                        <button type="button" className="quiet copies" onClick={() => setCopies(true)}>
                            Cc Bcc
                        </button>
                    )}
                </div>
                {copies && <PeopleField plugin={plugin} label="Cc" value={message.cc} onChange={(cc) => change({ cc })} bad={bad} />}
                {copies && <PeopleField plugin={plugin} label="Bcc" value={message.bcc} onChange={(bcc) => change({ bcc })} bad={bad} />}
                <LineField words="Subject" value={message.subject} maxLength={250} onChange={(event) => change({ subject: event.target.value })} />
                <Editor words="Write your message" value={message.body} autoFocus={!!from.reply && from.how !== "forward"} caretAtStart={!!from.reply} onChange={(body) => change({ body })} />
                {message.attachments.length > 0 && (
                    <ul className="files">
                        {message.attachments.map((file, n) => (
                            <li key={`${file.name}.${n}`}>
                                <Paperclip size={16} />
                                <span>{file.name}</span>
                                <small>{sizeOf(ms(file.size))}</small>
                                <button type="button" className="icon" aria-label={`Remove ${file.name}`} onClick={() => change({ attachments: message.attachments.filter((_, at) => at !== n) })}>
                                    <X size={16} />
                                </button>
                            </li>
                        ))}
                    </ul>
                )}
                {direct && (
                    <p className="hint direct" role="status">
                        {message.to.length + message.cc.length + message.bcc.length > 1 ? "They are" : `${message.to[0] ?? "They"} is`} here now: this goes directly, device to device, with no transaction.
                    </p>
                )}
                {attaching && <p className="hint">Sealing and storing {attaching}…</p>}
                {error && (
                    <p className="note failed" role="alert">
                        {error}
                    </p>
                )}
                {short && (
                    <div className="note failed room" role="alert">
                        <p>{short.words}</p>
                        <p className="kept">Your message is kept as a draft. Nothing was sent and nothing was charged.</p>
                        <div className="choices">
                            {short.kind !== "files-asked" && (
                                <button type="button" className="primary" onClick={openFiles}>
                                    {short.kind === "files-full" ? "Give more space" : "Open Files"}
                                </button>
                            )}
                            <button type="button" className="quiet" onClick={() => void attach(short.waiting)} disabled={!!attaching}>
                                Try again
                            </button>
                            <button type="button" className="quiet" onClick={() => setShort(null)}>
                                Leave the file out
                            </button>
                        </div>
                    </div>
                )}
                <footer>
                    <input ref={files} type="file" multiple hidden onChange={(event) => void attach(Array.from(event.target.files ?? []))} />
                    <button type="button" className="quiet" onClick={() => files.current?.click()} disabled={!!attaching}>
                        <Paperclip size={16} /> Attach a file
                    </button>
                    <label className="fate">
                        <Timer size={16} /> Disappears after
                        <select value={message.ttl_s} onChange={(event) => change({ ttl_s: Number(event.target.value) })} aria-label="When this message disappears">
                            <option value={0}>{usual} (your usual)</option>
                            {SPANS.filter((s) => s !== settings.ttl_s).map((s) => (
                                <option key={s} value={s}>
                                    {span(s)}
                                </option>
                            ))}
                        </select>
                    </label>
                </footer>
            </div>
        </section>
    );
};
