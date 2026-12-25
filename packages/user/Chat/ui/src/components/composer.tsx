// WHERE A MESSAGE IS WRITTEN. The draft is the plugin's (`set_draft`, a
// moment after the last key; every device of the account has it, and what
// another of them wrote comes with the conversation's live query), the
// reply is a bar above the text, and what is attached is checked against
// the caps before anything is read (lib/attachments.ts). On a wide frame
// Enter sends and Shift+Enter makes a line; on a phone Enter makes a line
// and the button sends.
import { CornerUpLeft, Paperclip, SendHorizontal, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import { MessageField } from "@/components/fields";
import { useChat } from "@/hooks/use-chat";
import { CAP_WORDS, OFFLINE_CAP, type Picked, TEXT_CAP, refusal } from "@/lib/attachments";
import { sizeOf } from "@/lib/format";
import { growToFit } from "@/lib/grow";
import { type Hex, type MessageLine, toHex, why } from "@/plugin";

/** How long after the last key the draft is given to the plugin. */
export const DRAFT_MS = 400;
/** How long after the last key the other side is told that nobody types any more. */
const TYPING_MS = 4000;

export const Composer = ({
    conv,
    draft,
    reply,
    onCancelReply,
    onSent,
}: {
    conv: Hex;
    /** The conversation's draft as the plugin says it now (its live query: also what another device of the account wrote). */
    draft: string;
    reply: MessageLine | null;
    onCancelReply: () => void;
    onSent: () => void;
}) => {
    const { plugin, narrow } = useChat();
    const [text, setText] = useState(draft);
    const [picked, setPicked] = useState<Picked[]>([]);
    const [error, setError] = useState("");
    const input = useRef<HTMLTextAreaElement>(null);
    // (The field grows with its text where the browser does not do that by itself: lib/grow.ts.)
    useLayoutEffect(() => {
        if (input.current) growToFit(input.current, getComputedStyle(input.current));
    }, [text]);
    /** What is in the composer now, for an answer that comes later. */
    const shown = useRef({ text, picked });
    shown.current = { text, picked };
    const files = useRef<HTMLInputElement>(null);

    // THE DRAFT: given to the plugin once after a burst of keys, and at once when the conversation is left.
    const unsaved = useRef<{ text: string; timer: ReturnType<typeof setTimeout> } | null>(null);
    const saveDraft = useCallback(
        (now: string) => {
            if (unsaved.current) clearTimeout(unsaved.current.timer);
            unsaved.current = null;
            void plugin.call("set_draft", { conv, text: now }).catch(() => undefined);
        },
        [plugin, conv],
    );
    // WHO TYPES: told when the first key of a burst falls, and untold when the keys stop.
    const typing = useRef<ReturnType<typeof setTimeout> | null>(null);
    const stopTyping = useCallback(() => {
        if (!typing.current) return;
        clearTimeout(typing.current);
        typing.current = null;
        void plugin.call("typing", { conv, on: false }).catch(() => undefined);
    }, [plugin, conv]);
    useEffect(
        () => () => {
            if (unsaved.current) saveDraft(unsaved.current.text);
            stopTyping();
        },
        [saveDraft, stopTyping],
    );

    // THE DRAFT ANOTHER DEVICE OF THE ACCOUNT WROTE: `draft` is the plugin's word at every answer of the
    // conversation's query. A new one is taken where the composer still shows what the plugin said BEFORE it and
    // nothing typed here waits to be given: what is being written is never replaced. (What this composer gave
    // comes back the same way and changes nothing, however late: by then it is not what the plugin said before.)
    const said = useRef(draft);
    useEffect(() => {
        const before = said.current;
        said.current = draft;
        if (unsaved.current) return;
        setText((now) => (now === before ? draft : now));
    }, [draft]);

    const typed = (now: string) => {
        setText(now);
        if (unsaved.current) clearTimeout(unsaved.current.timer);
        unsaved.current = { text: now, timer: setTimeout(() => saveDraft(now), DRAFT_MS) };
        if (!now) return stopTyping();
        if (typing.current) clearTimeout(typing.current);
        else void plugin.call("typing", { conv, on: true }).catch(() => undefined);
        typing.current = setTimeout(stopTyping, TYPING_MS);
    };

    const choose = async (list: FileList | null) => {
        setError("");
        let now = picked;
        for (const file of Array.from(list ?? [])) {
            const no = refusal(file, now);
            if (no) {
                setError(no);
                continue;
            }
            now = [...now, { name: file.name, mime: file.type || "application/octet-stream", bytes: new Uint8Array(await file.arrayBuffer()) }];
        }
        setPicked(now);
        if (files.current) files.current.value = "";
    };

    // SENT: the plugin stores the message at once and says so (`changed`: the bubble, "Sending"); its call answers
    // only when the transaction was applied or refused, which the bubble then says. So the composer is free again
    // as soon as the message is handed over. A call that is REFUSED was not stored: what was written comes back.
    const send = () => {
        const body = text.trim();
        const attached = picked;
        if (!body && attached.length === 0) return;
        setText("");
        setPicked([]);
        setError("");
        saveDraft("");
        stopTyping();
        const handed = plugin.call("send_text", {
            conv,
            text: body,
            reply_to: reply?.id ?? null,
            attachments: attached.map((p) => ({ name: p.name, mime: p.mime, bytes: toHex(p.bytes) })),
        });
        onSent();
        input.current?.focus();
        handed.catch((e) => {
            setError(why(e));
            // (Unless something else was written meanwhile: that stays, and the sentence says what happened.)
            if (shown.current.text || shown.current.picked.length) return;
            setText(body);
            setPicked(attached);
            if (body) saveDraft(body);
        });
    };

    const attached = picked.reduce((n, p) => n + p.bytes.length, 0);
    return (
        <div className="composer" data-testid="composer">
            {reply && (
                <div className="reply-bar" data-testid="reply-bar">
                    <CornerUpLeft aria-hidden />
                    <span className="reply-text">{reply.text || reply.attachments[0]?.name || "A message"}</span>
                    <button type="button" className="icon-btn" aria-label="Do not reply" onClick={onCancelReply}>
                        <X aria-hidden />
                    </button>
                </div>
            )}
            {picked.length > 0 && (
                <ul className="picked" data-testid="picked">
                    {picked.map((p, i) => (
                        <li key={`${i}.${p.name}`}>
                            <span className="file-name">{p.name}</span> <small className="muted">{sizeOf(p.bytes.length)}</small>
                            <button type="button" className="icon-btn" aria-label={`Remove ${p.name}`} onClick={() => setPicked(picked.filter((_, at) => at !== i))}>
                                <X aria-hidden />
                            </button>
                        </li>
                    ))}
                    {attached > OFFLINE_CAP && <li className="muted small">Too large to be left for somebody offline: it is delivered when they are online.</li>}
                </ul>
            )}
            {error && (
                <p role="alert" className="error" data-testid="composer-error">
                    {error}
                </p>
            )}
            <div className="composer-line">
                <input ref={files} type="file" multiple hidden data-testid="file-input" onChange={(e) => void choose(e.target.files)} />
                <button type="button" className="icon-btn" aria-label="Attach a picture or a file" title={CAP_WORDS} onClick={() => files.current?.click()}>
                    <Paperclip aria-hidden />
                </button>
                <MessageField
                    ref={input}
                    data-testid="composer-text"
                    words="Message"
                    rows={1}
                    maxLength={TEXT_CAP}
                    value={text}
                    onChange={(e) => typed(e.target.value)}
                    onKeyDown={(e) => {
                        if (e.key !== "Enter" || e.shiftKey || narrow || e.nativeEvent.isComposing) return;
                        e.preventDefault();
                        send();
                    }}
                />
                <button type="button" className="icon-btn send" aria-label="Send" data-testid="send" disabled={!text.trim() && picked.length === 0} onClick={send}>
                    <SendHorizontal aria-hidden />
                </button>
            </div>
            <p className="caps muted small" data-testid="caps">
                {CAP_WORDS}
            </p>
        </div>
    );
};
