// ONE CONVERSATION: who it is with, the thread, and the composer.
//
// Opening it marks it read (`mark_read`), and so does every change of it
// while it is on the screen. A REQUEST (a first message from somebody who
// is neither a contact nor accepted) is not marked read and shows the text
// only, with the two answers in place of the composer.
import { ArrowDown, ArrowLeft, Info, Phone, ShieldAlert, Video } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Composer } from "@/components/composer";
import { Face, GroupFace } from "@/components/face";
import { Message } from "@/components/message";
import { useChat, useEvent, useInfo, useThread } from "@/hooks/use-chat";
import { dayKey, dayName } from "@/lib/format";
import { type ConvInfo, type Hex, MAX_CALL_PARTIES, type MessageLine, isConv, ms, why } from "@/plugin";
import { Title } from "@/pages/list";

/** How long somebody is shown as typing after they last said so, if they never say they stopped. */
const TYPING_SHOWN_MS = 8000;
/** How many pages are read upwards to find the message a reply answers. */
const JUMP_PAGES = 5;

/** The other account of a conversation of two. */
export const peerOf = (info: ConvInfo, user: string) => (info.group ? undefined : (info.members.find((m) => m.account !== user) ?? info.members[0]));

const Typing = ({ conv }: { conv: Hex }) => {
    const { plugin, user } = useChat();
    const [typing, setTyping] = useState<string[]>([]);
    const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
    useEvent(plugin, "typing", (said) => {
        if (said.conv !== conv || said.account === user) return;
        const stop = () => {
            clearTimeout(timers.current.get(said.account));
            timers.current.delete(said.account);
            setTyping((had) => had.filter((a) => a !== said.account));
        };
        if (!said.on) return stop();
        clearTimeout(timers.current.get(said.account));
        timers.current.set(said.account, setTimeout(stop, TYPING_SHOWN_MS));
        setTyping((had) => (had.includes(said.account) ? had : [...had, said.account]));
    });
    useEffect(() => {
        const all = timers.current;
        return () => all.forEach((timer) => clearTimeout(timer));
    }, []);
    if (!typing.length) return null;
    return (
        <p className="typing" data-testid="typing" role="status">
            {typing.map((account, i) => (
                <span key={account}>
                    {i > 0 && ", "}
                    <Account name={account} />
                </span>
            ))}{" "}
            {typing.length === 1 ? "is" : "are"} typing…
        </p>
    );
};

/**
 * HOW WHAT IS WRITTEN HERE TRAVELS, where it is not by the chain: "Direct" while every other member has a verified
 * channel to this device (the plugin's word), "Relayed" where a server carries one of them (the connection's own
 * statistics). Nothing is said otherwise.
 */
const Route = ({ info, user }: { info: ConvInfo; user: string }) => {
    const { rtc } = useChat();
    const [, redraw] = useState(0);
    useEffect(() => rtc.subscribe(() => redraw((n) => n + 1)), [rtc]);
    if (!info.direct) return null;
    const relayed = info.members.some((m) => m.account !== user && rtc.route(m.account) === "relayed");
    return (
        <span className="route" data-testid="route" data-route={relayed ? "relayed" : "direct"} title={relayed ? "Sent through a relay, sealed: no transaction" : "Sent straight to their device: no transaction"}>
            {relayed ? "Relayed" : "Direct"}
        </span>
    );
};

const Conversation = ({ conv }: { conv: Hex }) => {
    const { plugin, user, narrow, calls, startCall } = useChat();
    const navigate = useNavigate();
    const { info, error: infoError, reload } = useInfo(conv);
    const thread = useThread(conv);
    const [reply, setReply] = useState<MessageLine | null>(null);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const request = info?.request ?? true;
    const act = useCallback(async (run: () => Promise<unknown>) => {
        setBusy(true);
        setError("");
        try {
            await run();
        } catch (e) {
            setError(why(e));
        } finally {
            setBusy(false);
        }
    }, []);

    // READ: when it is opened, and whenever something came while it is shown.
    const newest = thread.messages.at(-1)?.id;
    const known = !!info && !thread.loading;
    useEffect(() => {
        if (!known || request) return;
        void plugin.call("mark_read", { conv }).catch(() => undefined);
    }, [plugin, conv, known, request, newest]);

    // WHERE THE THREAD STANDS. At its end, it stays at its end as lines come; reading earlier lines, what was in
    // view stays in view when a page is put above it.
    const log = useRef<HTMLDivElement>(null);
    const stood = useRef({ height: 0, top: 0, atEnd: true, first: "" });
    const oldest = thread.messages[0]?.id ?? "";
    useLayoutEffect(() => {
        const box = log.current;
        if (!box) return;
        if (stood.current.atEnd) box.scrollTop = box.scrollHeight;
        else if (stood.current.first !== oldest) box.scrollTop = stood.current.top + (box.scrollHeight - stood.current.height);
        stood.current = { ...stood.current, height: box.scrollHeight, top: box.scrollTop, first: oldest };
    }, [thread.messages, oldest]);
    const scrolled = () => {
        const box = log.current;
        if (!box) return;
        stood.current = { height: box.scrollHeight, top: box.scrollTop, atEnd: box.scrollHeight - box.scrollTop - box.clientHeight < 60, first: oldest };
        if (box.scrollTop < 80 && thread.hasEarlier && !thread.busy) void thread.earlier();
    };

    // A REPLY'S "what it answers" is pressed: that message is shown, read from further up if it is not drawn.
    const [seeking, setSeeking] = useState<{ id: Hex; pages: number } | null>(null);
    useEffect(() => {
        if (!seeking) return;
        const at = log.current?.querySelector<HTMLElement>(`[data-mid="${seeking.id}"]`);
        if (at) {
            stood.current.atEnd = false;
            at.scrollIntoView?.({ block: "center" });
            at.classList.add("found");
            setTimeout(() => at.classList.remove("found"), 1600);
            return setSeeking(null);
        }
        if (thread.loading || thread.busy) return;
        if (!thread.hasEarlier || seeking.pages >= JUMP_PAGES) {
            setError("That message is not on this device any more.");
            return setSeeking(null);
        }
        stood.current.atEnd = false;
        void thread.earlier().then(() => setSeeking((now) => (now?.id === seeking.id ? { id: seeking.id, pages: seeking.pages + 1 } : now)));
    }, [seeking, thread]);
    const jump = useCallback((id: Hex) => setSeeking({ id, pages: 0 }), []);

    const rows = useMemo(() => {
        const out: ({ day: string; at: number } | MessageLine)[] = [];
        let day = "";
        for (const line of thread.messages) {
            const at = ms(line.sent_ms);
            const key = dayKey(at);
            if (key !== day) out.push({ day: (day = key), at });
            out.push(line);
        }
        return out;
    }, [thread.messages]);

    if (infoError && !info)
        return (
            <div className="nothing" data-testid="conversation-missing">
                <p role="alert">{infoError}</p>
                <Link to="/" className="btn">
                    Back to Chats
                </Link>
            </div>
        );
    const peer = info ? peerOf(info, user) : undefined;
    // A CALL: the press asks for the microphone (and the camera) and only then is anybody called (hooks/use-chat).
    // A group larger than a call holds is told so here, and nobody is rung.
    const inCall = calls.some((c) => c.state !== "ended");
    const call = (video: boolean) =>
        act(async () => {
            if (info?.group && info.members.length > MAX_CALL_PARTIES && !info.call_on)
                throw new Error(`Group calls are limited to ${MAX_CALL_PARTIES} people, and this group has ${info.members.length}.`);
            await startCall(conv, video).catch((e) => {
                throw new Error(`The call could not be started: ${why(e)}`);
            });
        });
    const left = info?.left ?? false;
    // The conversation with my own account, and a group I am the only member of: nobody else reads what is written.
    const notes = !!info && !info.group && peer?.account === user;
    const alone = !!info && info.group && !left && info.members.length === 1;
    return (
        <div className="conversation" data-testid="conversation" data-conv={conv}>
            <header className="conv-head">
                {narrow && (
                    <Link to="/" className="icon-btn" aria-label="Back to Chats" data-testid="back">
                        <ArrowLeft aria-hidden />
                    </Link>
                )}
                {info &&
                    (info.group ? <GroupFace id={conv} title={info.title} size={38} picture={info.picture} /> : peer && <Face account={peer.account} avatar={peer.avatar} size={38} online={peer.online} />)}
                <div className="conv-who">
                    {info && (
                        <span className="conv-title" data-testid="conv-title">
                            <Title line={{ group: info.group, peer: peer?.account ?? null, title: info.title }} />
                        </span>
                    )}
                    {info && (
                        <small className="muted">
                            {info.group ? `${info.members.length} ${info.members.length === 1 ? "member" : "members"}` : peer && <>{info.title && info.title !== peer.account && <Account name={peer.account} />} {peer.online ? "online" : ""}</>} <Route info={info} user={user} />
                        </small>
                    )}
                </div>
                <span className="grow" />
                {info && !request && !left && !notes && !alone && (
                    <>
                        <button type="button" className="icon-btn" aria-label="Voice call" data-testid="call-audio" disabled={busy || inCall} onClick={() => void call(false)}>
                            <Phone aria-hidden />
                        </button>
                        <button type="button" className="icon-btn" aria-label="Video call" data-testid="call-video" disabled={busy || inCall} onClick={() => void call(true)}>
                            <Video aria-hidden />
                        </button>
                    </>
                )}
                {info && !request && (
                    <Link to={`/c/${conv}/info`} className="icon-btn" aria-label={info.group ? "Group info" : "Conversation info"} data-testid="open-info">
                        <Info aria-hidden />
                    </Link>
                )}
            </header>
            {info?.call_on && !inCall && !left && (
                <div className="banner" data-testid="call-on" role="status">
                    <Phone aria-hidden />
                    <span>A call is on in this group.</span>
                    <button type="button" className="btn ok" data-testid="call-join" disabled={busy} onClick={() => void call(false)}>
                        Join
                    </button>
                </div>
            )}
            {info?.safety_changed && (
                <div className="banner warn" data-testid="safety-banner" role="status">
                    <ShieldAlert aria-hidden />
                    <span>
                        Safety info changed{peer ? <> for <Account name={peer.account} /></> : " for somebody in this group"}: their account's keys changed (it was set up again with another passkey). If you did not expect that, check with them another way before you go on.
                    </span>
                    <button type="button" className="btn" disabled={busy} onClick={() => void act(() => plugin.call("acknowledge_safety", { conv }).then(reload))}>
                        Acknowledge
                    </button>
                </div>
            )}
            <div className="log" ref={log} onScroll={scrolled} data-testid="log">
                {thread.hasEarlier && (
                    <button type="button" className="btn wide" data-testid="earlier" disabled={thread.busy} onClick={() => ((stood.current.atEnd = false), void thread.earlier())}>
                        Earlier messages
                    </button>
                )}
                {thread.error && (
                    <p role="alert" className="error pad">
                        {thread.error}
                    </p>
                )}
                <ol className="thread">
                    {rows.map((row) =>
                        "day" in row ? (
                            <li key={`day.${row.day}`} className="day" data-testid="day">
                                <span>{dayName(row.at)}</span>
                            </li>
                        ) : (
                            <Message key={row.id} conv={conv} line={row} group={info?.group ?? false} request={request} onReply={setReply} onJump={jump} onError={setError} />
                        ),
                    )}
                </ol>
                {!thread.loading && !thread.error && thread.messages.length === 0 && <p className="muted pad center">No messages yet.</p>}
                {thread.hasLater && (
                    <button type="button" className="btn wide" data-testid="latest" onClick={() => ((stood.current.atEnd = true), thread.latest())}>
                        <ArrowDown aria-hidden /> Newest messages
                    </button>
                )}
            </div>
            <Typing conv={conv} />
            {error && (
                <p role="alert" className="error pad" data-testid="conversation-error">
                    {error}
                </p>
            )}
            {info && request && (
                <div className="banner" data-testid="request-bar">
                    <span>
                        {peer ? <Account name={peer.account} /> : "Somebody"} is not in your contacts. Accept to answer and to see what is attached; they are not told whether you read this.
                    </span>
                    <button type="button" className="btn primary" disabled={busy} onClick={() => void act(() => plugin.call("accept_request", { conv }).then(reload))}>
                        Accept
                    </button>
                    <button type="button" className="btn" disabled={busy} onClick={() => void act(() => plugin.call("decline_request", { conv }).then(() => navigate("/")))}>
                        Delete
                    </button>
                </div>
            )}
            {notes && (
                <p className="banner" data-testid="notes-bar">
                    <span>Notes to self: only you read these. They are kept on this device and sent to nobody.</span>
                </p>
            )}
            {alone && (
                <p className="banner" data-testid="alone-bar">
                    <span>Only you are in this group. What you write is kept on this device; people you add later see what is written after they join.</span>
                    <Link to={`/c/${conv}/info`} className="btn" data-testid="alone-add">
                        Add people
                    </Link>
                </p>
            )}
            {info && left && (
                <p className="banner" data-testid="left-bar">
                    You are no longer in this group. What was said while you were is kept here.
                </p>
            )}
            {info && !request && !left && (
                <Composer
                    conv={conv}
                    draft={info.draft}
                    reply={reply}
                    onCancelReply={() => setReply(null)}
                    onSent={() => {
                        setReply(null);
                        stood.current.atEnd = true;
                        thread.reload();
                    }}
                />
            )}
        </div>
    );
};

export const ConversationPage = () => {
    const { conv } = useParams();
    if (!isConv(conv))
        return (
            <div className="nothing" data-testid="conversation-missing">
                <p>There is no such conversation.</p>
                <Link to="/" className="btn">
                    Back to Chats
                </Link>
            </div>
        );
    return <Conversation key={conv} conv={conv} />;
};
