// A PUBLIC ROOM (../rooms.ts): its messages, each with who wrote it and
// what they are in the room; what is pinned, under the head; and, where
// the field to write in would be, what the person's standing leaves them:
// the field (somebody in the room), ONE button to join (somebody who is
// not), a line where only those who keep the room write, or why they were
// removed.
//
// WHAT CAN BE DONE TO A MESSAGE is a menu on it, and it offers only what
// the person may do: a right they have not is not drawn at all. (Whoever
// may remove people removes members; an administrator only the owner does,
// and the owner nobody.)
//
// EARLIER MESSAGES are asked for when the person scrolls up to the first
// one held (once for each first one), or presses for them. What is before
// the messages held is said at their top in one of four shapes
// (`RoomThread.earlier`). Nothing is asked by a clock, and nothing again by
// itself after an asking found none.
import { ArrowLeft, Ban, BellOff, Copy, CornerUpLeft, History, Info, MoreHorizontal, Pin, PinOff, RotateCw, SendHorizontal, Trash2, UserMinus, X } from "lucide-react";
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, Outlet, useParams } from "react-router-dom";

import { Drawn, NoMessage } from "@/components/drawn";
import { Face } from "@/components/face";
import { MessageField } from "@/components/fields";
import { RoomFace, Tag, Writer } from "@/components/room-parts";
import { useChat } from "@/hooks/use-chat";
import { useGivenRooms, useLive, useRooms } from "@/hooks/use-rooms";
import { clock, dateName, dayKey, dayName } from "@/lib/format";
import { Nothing } from "@/pages/shell";
import { why } from "@/plugin";
import { type RoomInfo, type RoomMessage, type RoomRight, type RoomThread, type Rooms, countsOf } from "@/rooms";

/** The most characters of one message. */
const TEXT_MOST = 4000;
const NONE: RoomMessage[] = [];

/**
 * A room's addresses are the page's ONLY WHERE IT WAS GIVEN ROOMS: otherwise they are addresses it does not know, and
 * draw what any such address draws. (This is the one place that says so: every view of a room is under it.)
 */
export const RoomsOnly = () => (useRooms() ? <Outlet /> : <Nothing />);

/** Who a message names: the name somebody goes by, or their account. */
const nameOf = (line: RoomMessage) => line.from.name || `@${line.from.account}`;

const Composer = ({ rooms, handle, reply, onCancelReply, onSent }: { rooms: Rooms; handle: string; reply: RoomMessage | null; onCancelReply: () => void; onSent: () => void }) => {
    const { narrow } = useChat();
    const [text, setText] = useState("");
    const [error, setError] = useState("");
    const input = useRef<HTMLTextAreaElement>(null);
    const send = () => {
        const body = text.trim();
        if (!body) return;
        setText("");
        setError("");
        onSent();
        input.current?.focus();
        rooms.send(handle, body, reply?.id ?? null).catch((e) => {
            setError(why(e));
            // (Unless something else was written meanwhile: that stays.)
            setText((now) => now || body);
        });
    };
    return (
        <div className="composer" data-testid="room-composer">
            {reply && (
                <div className="reply-bar" data-testid="reply-bar">
                    <CornerUpLeft aria-hidden />
                    <span className="reply-text">
                        <strong>{reply.mine ? "You" : nameOf(reply)}</strong> {reply.text}
                    </span>
                    <button type="button" className="icon-btn" aria-label="Do not reply" onClick={onCancelReply}>
                        <X aria-hidden />
                    </button>
                </div>
            )}
            {error && (
                <p role="alert" className="error" data-testid="room-composer-error">
                    {error}
                </p>
            )}
            <div className="composer-line">
                <MessageField
                    ref={input}
                    data-testid="room-text"
                    words="Message"
                    rows={1}
                    maxLength={TEXT_MOST}
                    value={text}
                    onChange={(e) => setText(e.target.value)}
                    onKeyDown={(e) => {
                        if (e.key !== "Enter" || e.shiftKey || narrow || e.nativeEvent.isComposing) return;
                        e.preventDefault();
                        send();
                    }}
                />
                <button type="button" className="icon-btn send" aria-label="Send" data-testid="room-send" disabled={!text.trim()} onClick={send}>
                    <SendHorizontal aria-hidden />
                </button>
            </div>
        </div>
    );
};

/** What the person may do to one message, and nothing they may not. */
const Menu = ({ line, pinned, may, onReply, onCopy, onErase, onPin, onRemove }: { line: RoomMessage; pinned: boolean; may: { reply: boolean; erase: boolean; pin: boolean; remove: boolean }; onReply: () => void; onCopy: () => void; onErase: () => void; onPin: () => void; onRemove: () => void }) => {
    /** What was pressed once and takes a second press: it cannot be taken back. */
    const [sure, setSure] = useState<"erase" | "remove" | null>(null);
    const box = useRef<HTMLDivElement>(null);
    // (Nothing is answered to React from here: a newer engine's `scrollIntoView` answers a promise, and what an
    // effect answers is called when the menu goes.)
    useEffect(() => {
        box.current?.scrollIntoView?.({ block: "nearest" });
    }, []);
    return (
        <div ref={box} className="menu" role="menu" aria-label="Message actions" data-testid="message-menu">
            {may.reply && (
                <button type="button" role="menuitem" className="menu-item" data-testid="menu-reply" onClick={onReply}>
                    <CornerUpLeft aria-hidden /> Reply
                </button>
            )}
            <button type="button" role="menuitem" className="menu-item" data-testid="menu-copy" onClick={onCopy}>
                <Copy aria-hidden /> Copy
            </button>
            {may.pin && (
                <button type="button" role="menuitem" className="menu-item" data-testid="menu-pin" onClick={onPin}>
                    {pinned ? <PinOff aria-hidden /> : <Pin aria-hidden />} {pinned ? "Unpin" : "Pin"}
                </button>
            )}
            {may.erase &&
                (sure === "erase" ? (
                    <button type="button" role="menuitem" className="menu-item danger" data-testid="menu-delete-sure" onClick={onErase}>
                        <Trash2 aria-hidden /> Delete for everyone
                    </button>
                ) : (
                    <button type="button" role="menuitem" className="menu-item danger" data-testid="menu-delete" onClick={() => setSure("erase")}>
                        <Trash2 aria-hidden /> Delete
                    </button>
                ))}
            {may.remove &&
                (sure === "remove" ? (
                    <button type="button" role="menuitem" className="menu-item danger" data-testid="menu-remove-sure" onClick={onRemove}>
                        <UserMinus aria-hidden /> Remove {nameOf(line)}
                    </button>
                ) : (
                    <button type="button" role="menuitem" className="menu-item danger" data-testid="menu-remove" onClick={() => setSure("remove")}>
                        <UserMinus aria-hidden /> Remove from room
                    </button>
                ))}
        </div>
    );
};

const Line = ({ line, lead, found, open, onMore, onJump, onFound, menu }: { line: RoomMessage; lead: boolean; found: boolean; open: boolean; onMore: () => void; onJump: (id: string) => void; onFound: () => void; menu: ReactNode }) => {
    if (line.kind === "note")
        return (
            <li className="system" data-testid="room-note" data-mid={line.id}>
                <span>
                    {line.mine ? "You" : <Writer person={line.from} />} {line.text} <time className="muted">{clock(line.at)}</time>
                </span>
            </li>
        );
    const at = clock(line.at);
    return (
        <li className={`msg room-msg${line.mine ? " mine" : ""}${lead ? " lead" : ""}${found ? " found" : ""}`} data-testid="room-message" data-mid={line.id} onAnimationEnd={onFound}>
            {!line.mine && <span className="room-writer-face">{lead && <Face account={line.from.account} size={32} />}</span>}
            <div className="bubble">
                {!line.mine && lead && (
                    <span className="from" data-testid="room-from">
                        <Writer person={line.from} />
                        <Tag tag={line.from.tag} />
                    </span>
                )}
                {line.reply && (
                    <button type="button" className="quote" data-testid="reply-quote" onClick={() => onJump(line.reply!.id)}>
                        <CornerUpLeft aria-hidden />
                        <span className="quote-text">
                            {line.reply.text ? (
                                <>
                                    <strong>{line.reply.mine ? "You" : line.reply.name}</strong> {line.reply.text}
                                </>
                            ) : (
                                "Deleted message"
                            )}
                        </span>
                    </button>
                )}
                <p className="text">{line.text}</p>
                <span className="meta">{at && <time>{at}</time>}</span>
            </div>
            <button type="button" className="icon-btn more" aria-label="Message actions" aria-haspopup="menu" aria-expanded={open} data-testid="message-more" onClick={onMore}>
                <MoreHorizontal aria-hidden />
            </button>
            {menu}
        </li>
    );
};

const Room = ({ rooms, handle }: { rooms: Rooms; handle: string }) => {
    const { narrow } = useChat();
    const info = useLive<RoomInfo | null>((tell) => rooms.room(handle, tell), `room.${handle}`);
    const thread = useLive<RoomThread>((tell) => rooms.thread(handle, tell), `thread.${handle}`);
    const [reply, setReply] = useState<RoomMessage | null>(null);
    const [menu, setMenu] = useState<string | null>(null);
    const [found, setFound] = useState<string | null>(null);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const messages = thread?.messages ?? NONE;
    const earlier = thread?.earlier;
    const act = (run: Promise<unknown>) => {
        setError("");
        setBusy(true);
        void run.catch((e) => setError(why(e))).finally(() => setBusy(false));
    };

    // READ: while the room is on the screen with its newest message, for somebody who is in it.
    const inside = info?.standing === "in";
    const newest = messages.at(-1)?.id ?? "";
    useEffect(() => {
        if (inside && newest) rooms.read(handle);
    }, [rooms, handle, inside, newest]);

    // WHERE THE THREAD STANDS. At its end, it stays at its end as messages come; reading earlier ones, what was in
    // view stays in view when messages are put above it.
    const log = useRef<HTMLDivElement>(null);
    const stood = useRef({ height: 0, top: 0, atEnd: true, first: "" });
    const oldest = messages[0]?.id ?? "";
    useLayoutEffect(() => {
        const box = log.current;
        if (!box) return;
        if (stood.current.atEnd) box.scrollTop = box.scrollHeight;
        else if (stood.current.first !== oldest) box.scrollTop = stood.current.top + (box.scrollHeight - stood.current.height);
        stood.current = { ...stood.current, height: box.scrollHeight, top: box.scrollTop, first: oldest };
    }, [messages, oldest, earlier]);

    // EARLIER MESSAGES are asked for ONCE for each first message held: scrolling on at the top asks nothing again,
    // and after an asking that found none only the person's own press asks.
    const askedAt = useRef<string | null>(null);
    const ask = (pressed: boolean) => {
        if (!pressed && askedAt.current === oldest) return;
        askedAt.current = oldest;
        stood.current.atEnd = false;
        rooms.earlier(handle);
    };
    const scrolled = () => {
        const box = log.current;
        if (!box) return;
        // (Up, by the person: where the thread was put by this page itself, nothing was scrolled.)
        const up = box.scrollTop < stood.current.top;
        stood.current = { height: box.scrollHeight, top: box.scrollTop, atEnd: box.scrollHeight - box.scrollTop - box.clientHeight < 60, first: oldest };
        if (up && box.scrollTop < 80 && earlier === "more") ask(false);
    };

    /** The message something points at (what a reply answers, what is pinned) is shown, where it is held. */
    const jump = (id: string) => {
        const at = log.current?.querySelector<HTMLElement>(`[data-mid="${id}"]`);
        if (!at) return;
        stood.current.atEnd = false;
        at.scrollIntoView?.({ block: "center" });
        setFound(id);
    };

    const rows = useMemo(() => {
        const out: ({ day: string; at: number } | { line: RoomMessage; lead: boolean })[] = [];
        let day = "";
        let before: RoomMessage | null = null;
        for (const line of messages) {
            const key = dayKey(line.at);
            const turned = !!key && key !== day;
            if (turned) out.push({ day: (day = key), at: line.at });
            out.push({ line, lead: turned || !before || before.kind !== "text" || before.from.account !== line.from.account });
            before = line;
        }
        return out;
    }, [messages]);

    if (info === undefined) return <div className="conversation" data-testid="room" data-room={handle} />;
    if (info === null)
        return (
            <div className="nothing" data-testid="room-missing">
                <p role="alert">There is no such room.</p>
                <Link to="/" className="btn">
                    Back to Chats
                </Link>
            </div>
        );
    const can = (right: RoomRight) => inside && info.rights.includes(right);
    /** Whether the person writes here: in the room, and where only those who keep it write, one of them. */
    const writes = inside && (!info.announce || info.tag !== null);
    const copy = (line: RoomMessage) => void navigator.clipboard?.writeText(line.text).catch(() => undefined);
    return (
        <div
            className="conversation room"
            data-testid="room"
            data-room={handle}
            data-standing={info.standing}
            onKeyDown={(e) => e.key === "Escape" && setMenu(null)}
        >
            <header className="conv-head">
                {narrow && (
                    <Link to="/" className="icon-btn" aria-label="Back to Chats" data-testid="back">
                        <ArrowLeft aria-hidden />
                    </Link>
                )}
                <Link to={`/r/${handle}/info`} className="room-head" aria-label="Room info" data-testid="room-head">
                    <RoomFace room={info} size={38} />
                    <span className="conv-who">
                        <span className="conv-title" data-testid="room-title">
                            {info.name}
                        </span>
                        <small className="muted" data-testid="room-counts">
                            {countsOf(info)}
                        </small>
                    </span>
                    <span className="grow" />
                    {info.muted && <BellOff className="muted-mark" role="img" aria-label="Muted" />}
                    <Info className="head-info" aria-hidden />
                </Link>
            </header>
            {info.pinned && (
                <button type="button" className="pin-bar" data-testid="pin-bar" onClick={() => jump(info.pinned!.id)}>
                    <Pin aria-hidden />
                    <span className="pin-text">
                        <strong>Pinned message</strong>
                        <span data-testid="pin-text">{info.pinned.text}</span>
                    </span>
                </button>
            )}
            <div className="log" ref={log} onScroll={scrolled} data-testid="room-log" onClick={(e) => !(e.target as Element).closest(".menu, .more") && setMenu(null)}>
                {thread && (
                    <div className="earlier-top" data-testid="earlier-top" data-earlier={earlier}>
                        {earlier === "more" && (
                            <button type="button" className="text-btn" data-testid="earlier-ask" onClick={() => ask(true)}>
                                Earlier messages
                            </button>
                        )}
                        {earlier === "arriving" && (
                            <span className="dots" role="status" aria-label="Earlier messages are coming" data-testid="earlier-arriving">
                                <i />
                                <i />
                                <i />
                            </span>
                        )}
                        {earlier === "none" && (
                            <span className="held-from" data-testid="earlier-none">
                                <History aria-hidden />
                                {messages[0] && <span data-testid="held-from">Since {dateName(messages[0].at)}</span>}
                                <button type="button" className="icon-btn" aria-label="Ask again for earlier messages" title="Ask again" data-testid="earlier-again" onClick={() => ask(true)}>
                                    <RotateCw aria-hidden />
                                </button>
                            </span>
                        )}
                        {earlier === "start" && (
                            <span className="room-created" data-testid="room-created">
                                Room created · {dateName(info.created)}
                            </span>
                        )}
                    </div>
                )}
                <ol className="thread">
                    {rows.map((row) =>
                        "day" in row ? (
                            <li key={`day.${row.day}`} className="day" data-testid="day">
                                <span>{dayName(row.at)}</span>
                            </li>
                        ) : (
                            <Drawn key={row.line.id} of={row.line} instead={<NoMessage id={row.line.id} />}>
                                <Line
                                    line={row.line}
                                    lead={row.lead}
                                    found={found === row.line.id}
                                    open={menu === row.line.id}
                                    onMore={() => setMenu(menu === row.line.id ? null : row.line.id)}
                                    onJump={jump}
                                    onFound={() => setFound(null)}
                                    menu={
                                        menu === row.line.id && (
                                            <Menu
                                                line={row.line}
                                                pinned={info.pinned?.id === row.line.id}
                                                may={{ reply: writes, erase: inside && (row.line.mine || can("delete")), pin: can("pin"), remove: can("remove") && !row.line.mine && (row.line.from.tag === null || (info.tag === "owner" && row.line.from.tag !== "owner")) }}
                                                onReply={() => (setMenu(null), setReply(row.line))}
                                                onCopy={() => (setMenu(null), copy(row.line))}
                                                onErase={() => (setMenu(null), act(rooms.erase(handle, row.line.id)))}
                                                onPin={() => (setMenu(null), act(rooms.pin(handle, info.pinned?.id === row.line.id ? null : row.line.id)))}
                                                onRemove={() => (setMenu(null), act(rooms.remove(handle, row.line.from.account)))}
                                            />
                                        )
                                    }
                                />
                            </Drawn>
                        ),
                    )}
                </ol>
                {thread && messages.length === 0 && <p className="muted pad center">No messages yet.</p>}
            </div>
            {error && (
                <p role="alert" className="error pad" data-testid="room-error">
                    {error}
                </p>
            )}
            {info.standing === "out" && (
                <div className="composer join-bar">
                    <button type="button" className="btn primary wide-btn" data-testid="room-join" disabled={busy} onClick={() => ((stood.current.atEnd = true), act(rooms.join(handle)))}>
                        Join
                    </button>
                </div>
            )}
            {info.standing === "removed" && (
                <p className="composer stand-bar" data-testid="room-removed">
                    <Ban aria-hidden />
                    <span>
                        <strong>You were removed from this room</strong>
                        {info.why && <small data-testid="removed-why">{info.why}</small>}
                    </span>
                </p>
            )}
            {inside && !writes && (
                <p className="composer stand-bar quiet" data-testid="room-announce">
                    Only admins can post here
                </p>
            )}
            {writes && (
                <Composer
                    rooms={rooms}
                    handle={handle}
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

export const RoomPage = () => {
    const { handle } = useParams();
    const rooms = useGivenRooms();
    if (!handle) return <Nothing />;
    return <Room key={handle} rooms={rooms} handle={handle} />;
};
