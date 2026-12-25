// ONE CONVERSATION: who it is with, the thread, and the composer.
//
// What is drawn of it is two live queries (hooks/use-chat.tsx `useInfo`,
// `useThread`): a line that comes, a state that changes, a draft another
// device wrote are drawn when the plugin answers them again. Nothing is
// read after a command.
//
// OPENING IT IS SAID TO THE PLUGIN ONCE (`opened`, below `Opened`): a
// query asks nobody and does nothing, so the work an opening starts is
// asked for by that.
//
// Opening it marks it read (`mark_read`), and so does every line that
// comes while it is on the screen: ON THIS DEVICE ONLY. The page is here
// because its address says so, which is no press, so nothing is signed and
// nothing is sent for it; the plugin sends the read receipts with the next
// message the person writes here. A REQUEST (a first message from somebody
// who is neither a contact nor accepted) is not marked read and shows the
// text only, with the two answers in place of the composer.
import { ArrowDown, ArrowLeft, Headphones, Info, ShieldAlert } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, Outlet, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Composer } from "@/components/composer";
import { Drawn, NoMessage } from "@/components/drawn";
import { Face, GroupFace } from "@/components/face";
import { HuddleOnLine, HuddlePanel, known as hasWords, miniId } from "@/components/huddle";
import { Message } from "@/components/message";
import { useChat, useEvent, useInfo, useThread } from "@/hooks/use-chat";
import { sameAccount } from "@/lib/account";
import { dayKey, dayName } from "@/lib/format";
import { type ConvInfo, type Hex, type MessageLine, isConv, ms, why } from "@/plugin";
import { Title } from "@/pages/list";

/** How long somebody is shown as typing after they last said so, if they never say they stopped. */
const TYPING_SHOWN_MS = 8000;
/** How many pages are asked for upwards to find the message a reply answers. */
const JUMP_PAGES = 5;
export const NO_SUCH = "There is no such conversation.";

/** The other account of a conversation of two; of the conversation with oneself, the account itself. (The plugin says of such a conversation that one member and no other.) */
const peerOf = (info: ConvInfo) => (info.group ? undefined : info.members[0]);

const Typing = ({ conv }: { conv: Hex }) => {
    const { plugin, me } = useChat();
    const [typing, setTyping] = useState<string[]>([]);
    const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
    useEvent(plugin, "typing", (said) => {
        if (said.conv !== conv || me(said.account)) return;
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
const Route = ({ info }: { info: ConvInfo }) => {
    const { rtc, me } = useChat();
    const [, redraw] = useState(0);
    useEffect(() => rtc.subscribe(() => redraw((n) => n + 1)), [rtc]);
    if (!info.direct) return null;
    const relayed = info.members.some((m) => !me(m.account) && rtc.route(m.account) === "relayed");
    return (
        <span className="route" data-testid="route" data-route={relayed ? "relayed" : "direct"} title={relayed ? "Sent through a relay, sealed: no transaction" : "Sent straight to their device: no transaction"}>
            {relayed ? "Relayed" : "Direct"}
        </span>
    );
};

/** A huddle that cannot be drawn. */
const NoHuddle = () => (
    <section className="huddle" data-testid="unshown" aria-label="Huddle">
        <span className="muted">This huddle cannot be shown.</span>
    </section>
);

const Conversation = ({ conv }: { conv: Hex }) => {
    const { plugin, me, rtc, narrow, calls, inCall } = useChat();
    const navigate = useNavigate();
    const { info, missing, error: infoError } = useInfo(conv);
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

    // READ: when it is opened, and whenever something came while it is shown. (On the device: no transaction.)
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
        if (box.scrollTop < 80 && thread.hasEarlier && !thread.busy) thread.earlier();
    };

    // A REPLY'S "what it answers" is pressed: that message is shown, asked for from further up if it is not drawn (a
    // page's worth at a time, each when the one before was answered).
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
        thread.earlier();
        setSeeking({ id: seeking.id, pages: seeking.pages + 1 });
    }, [seeking, thread]);
    const jump = useCallback((id: Hex) => setSeeking({ id, pages: 0 }), []);

    const rows = useMemo(() => {
        const out: ({ day: string; at: number } | MessageLine)[] = [];
        let day = "";
        for (const line of thread.messages) {
            const at = ms(line.sent_ms);
            const key = dayKey(at);
            // (A line whose time is no date has no day of its own: it stands where the plugin put it, under the day before it.)
            if (key && key !== day) out.push({ day: (day = key), at });
            out.push(line);
        }
        return out;
    }, [thread.messages]);

    // The plugin has no such conversation (any more), or did not say. (Not while a command is on its way: one that
    // deletes the conversation goes back to the list when it is done.)
    const gone = missing && !busy ? NO_SUCH : infoError;
    if (gone && !info)
        return (
            <div className="nothing" data-testid="conversation-missing">
                <p role="alert">{gone}</p>
                <Link to="/" className="btn">
                    Back to Chats
                </Link>
            </div>
        );
    const peer = info ? peerOf(info) : undefined;
    // A HUDDLE STARTS WITH SOUND ONLY: a person turns their camera on in it.
    const huddle = () =>
        act(() =>
            rtc.startCall(conv, false).catch((e) => {
                throw new Error(`The huddle could not be started: ${why(e)}`);
            }),
        );
    const left = info?.left ?? false;
    // The conversation with my own account, and a group I am the only member of: nobody else reads what is written.
    const notes = !!info && !info.group && !!peer && me(peer.account);
    const alone = !!info && info.group && !left && info.members.length === 1;
    /** Somebody else is here to talk to. */
    const huddles = !!info && !request && !left && !notes && !alone;
    // THE CALL OF THIS CONVERSATION that the plugin tells this device of (the person is in it, or it rings here, or
    // it just ended), drawn under the head; and a huddle that is on here WITHOUT the person, as the conversation says.
    const here = calls.filter(hasWords).find((c) => c.conv === conv);
    const mine = here && here.state !== "ended";
    const on = huddles && !mine ? (info?.huddle ?? null) : null;
    /** The person is in a call of another conversation: none is begun here meanwhile (that call's own bar says so). */
    const elsewhere = inCall && inCall.conv !== conv ? inCall : undefined;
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
                            {info.group ? `${info.members.length} ${info.members.length === 1 ? "member" : "members"}` : peer && <>{info.title && !sameAccount(info.title, peer.account) && <Account name={peer.account} />} {peer.online ? "online" : ""}</>} <Route info={info} />
                        </small>
                    )}
                </div>
                <span className="grow" />
                {huddles && !mine && !on && (
                    <button type="button" className="icon-btn" aria-label="Huddle" title="Huddle" data-testid="huddle-start" disabled={busy || !!elsewhere} aria-describedby={elsewhere ? miniId(elsewhere.call) : undefined} onClick={() => void huddle()}>
                        <Headphones aria-hidden />
                    </button>
                )}
                {info && !request && (
                    <Link to={`/c/${conv}/info`} className="icon-btn" aria-label={info.group ? "Group info" : "Conversation info"} data-testid="open-info">
                        <Info aria-hidden />
                    </Link>
                )}
            </header>
            {/* (What another account's device says of a huddle must not take the conversation down: components/drawn.tsx.) */}
            {on && (
                <Drawn of={on} instead={<NoHuddle />}>
                    <HuddleOnLine conv={conv} huddle={on} info={info} onError={setError} />
                </Drawn>
            )}
            {here && (
                <Drawn of={here} instead={<NoHuddle />}>
                    <HuddlePanel call={here} info={info} />
                </Drawn>
            )}
            {info?.safety_changed && (
                <div className="banner warn" data-testid="safety-banner" role="status">
                    <ShieldAlert aria-hidden />
                    <span>
                        Safety info changed{peer ? <> for <Account name={peer.account} /></> : " for somebody in this group"}: they published a new chat key. If you did not expect that, check with them another way before you go on.
                    </span>
                    <button type="button" className="btn" disabled={busy} onClick={() => void act(() => plugin.call("acknowledge_safety", { conv }))}>
                        Acknowledge
                    </button>
                </div>
            )}
            <div className="log" ref={log} onScroll={scrolled} data-testid="log">
                {thread.hasEarlier && (
                    <button type="button" className="btn wide" data-testid="earlier" disabled={thread.busy} onClick={() => ((stood.current.atEnd = false), thread.earlier())}>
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
                            <Drawn key={row.id} of={row} instead={<NoMessage id={row.id} />}>
                                <Message conv={conv} line={row} group={info?.group ?? false} request={request} onReply={setReply} onJump={jump} onError={setError} />
                            </Drawn>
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
                    <button type="button" className="btn primary" disabled={busy} onClick={() => void act(() => plugin.call("accept_request", { conv }))}>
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
                    }}
                />
            )}
        </div>
    );
};

/**
 * A CONVERSATION IS OPEN, its thread or its sheet: the plugin is told so ONCE for each that is opened (`opened`), and
 * not again while the person goes between the two. That is the work an opening starts (what waits for the other
 * account's first chat key is looked at again, a direct channel is wanted, names that are not fresh are asked for);
 * what it brings is answered by the open queries.
 */
export const Opened = () => {
    const { plugin } = useChat();
    const { conv } = useParams();
    const open = isConv(conv) ? conv : null;
    useEffect(() => {
        if (open) void plugin.call("opened", { conv: open }).catch(() => undefined);
    }, [plugin, open]);
    return <Outlet />;
};

export const ConversationPage = () => {
    const { conv } = useParams();
    if (!isConv(conv))
        return (
            <div className="nothing" data-testid="conversation-missing">
                <p>{NO_SUCH}</p>
                <Link to="/" className="btn">
                    Back to Chats
                </Link>
            </div>
        );
    return <Conversation key={conv} conv={conv} />;
};
