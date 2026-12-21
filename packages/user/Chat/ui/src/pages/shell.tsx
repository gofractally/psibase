// THE FRAME OF EVERY SCREEN.
//
// A wide frame: the list at the side, with the ways to a new message and a
// new group at its top, and the open conversation beside it. A phone
// (the dock's "narrow", 700 px or less): ONE pane at a time, and the
// navigation as a bar at the bottom of the frame, clear of the device's
// own strip; inside a conversation the bar gives way to the composer and
// the way back is the conversation's own first button (a PWA has no
// browser Back).
//
// NO BAR IS DRAWN HERE: the one bar is the dock's (the network, which app,
// the account). Chat is used in Home and nowhere else (main.tsx).
//
// NOT LIVE: where what is shown is not being kept current (the plugin's
// state says so, or the lists' answers say the node sends the plugin no
// events now), ONE MARK says it, on every screen. Why is the mark's title;
// no sentence is drawn. What came meanwhile is looked for when the person
// does something: opens Chat, comes back to the list (`refresh`, here),
// opens a conversation (`opened`, pages/conversation.tsx). NEVER BY A TIMER.
import { Compass, MessageCircle, MessageSquarePlus, MessagesSquare, UsersRound } from "lucide-react";
import { useEffect, useRef } from "react";
import { Link, Outlet, useLocation } from "react-router-dom";

import { CallBar } from "@/components/call-bar";
import { useChat, useConversations } from "@/hooks/use-chat";
import { ConversationList } from "@/pages/list";

/** The mark's title where the plugin itself is current and the node sends it no events. */
const UNFOLLOWED = "What others send does not arrive by itself right now.";

export const Shell = () => {
    const { narrow, behind, reads, rooms } = useChat();
    const { pathname } = useLocation();
    const list = useConversations();
    const atList = pathname === "/";
    // THE PERSON OPENED CHAT, OR CAME BACK TO THE LIST: said to the plugin then, and at no other time (../reads.ts `refresh`).
    const came = useRef(false);
    useEffect(() => {
        if (atList || !came.current) reads.refresh();
        came.current = true;
    }, [reads, atList]);
    const inConversation = pathname.startsWith("/c/") || pathname.startsWith("/r/");
    const unread = list.lines.reduce((n, line) => n + line.unread, 0);
    const requests = list.requests.length;
    const notLive = behind || (list.unfollowed ? UNFOLLOWED : "");
    return (
        <div className="chat" data-testid="shell" data-narrow={narrow ? "1" : "0"}>
            {notLive && (
                <p role="status" className="not-live" data-testid="not-live" title={notLive}>
                    <span className="dot" aria-hidden />
                    Not live
                </p>
            )}
            <CallBar />
            <div className="panes">
                {(!narrow || atList) && (
                    <aside className="side" data-testid="pane-list">
                        <div className="side-top">
                            <h1>Chats</h1>
                            {rooms && (
                                <Link to="/rooms" className="icon-btn" title="Find rooms" aria-label="Find rooms" data-testid="nav-rooms">
                                    <Compass aria-hidden />
                                </Link>
                            )}
                            {!narrow && (
                                <nav aria-label="Chat" className="side-nav">
                                    <Link to="/new" className="icon-btn" title="New message" aria-label="New message" data-testid="nav-new">
                                        <MessageSquarePlus aria-hidden />
                                    </Link>
                                    <Link to="/new-group" className="icon-btn" title="New group" aria-label="New group" data-testid="nav-new-group">
                                        <UsersRound aria-hidden />
                                    </Link>
                                    {rooms && (
                                        <Link to="/new-room" className="icon-btn" title="New room" aria-label="New room" data-testid="nav-new-room">
                                            <MessagesSquare aria-hidden />
                                        </Link>
                                    )}
                                </nav>
                            )}
                        </div>
                        <ConversationList list={list} />
                    </aside>
                )}
                {(!narrow || !atList) && (
                    <main className="main" data-testid="pane-main">
                        <Outlet />
                    </main>
                )}
            </div>
            {narrow && !inConversation && (
                <nav aria-label="Chat" className="tabs" data-testid="tabs">
                    <Link to="/" aria-current={atList ? "page" : undefined}>
                        <MessageCircle aria-hidden />
                        <span>Chats{unread + requests > 0 ? ` (${unread + requests})` : ""}</span>
                    </Link>
                    <Link to="/new" aria-current={pathname === "/new" ? "page" : undefined} data-testid="nav-new">
                        <MessageSquarePlus aria-hidden />
                        <span>New message</span>
                    </Link>
                    <Link to="/new-group" aria-current={pathname === "/new-group" ? "page" : undefined} data-testid="nav-new-group">
                        <UsersRound aria-hidden />
                        <span>New group</span>
                    </Link>
                    {rooms && (
                        <Link to="/new-room" aria-current={pathname === "/new-room" ? "page" : undefined} data-testid="nav-new-room">
                            <MessagesSquare aria-hidden />
                            <span>New room</span>
                        </Link>
                    )}
                </nav>
            )}
        </div>
    );
};

/**
 * WHAT IS DRAWN WHERE DRAWING A ROUTE THREW outside a row (the routes' `errorElement`, ../app.tsx): this page's own
 * words with the one way on, never the router's screen. Where one pane threw, the rest of the page stays.
 */
export const Broken = () => (
    <div className="nothing" data-testid="broken">
        <p role="alert">Something went wrong.</p>
        <Link to="/" className="btn">
            Back to Chats
        </Link>
    </div>
);

/**
 * What the side of the list shows when no conversation is open (a wide frame only). HOW MESSAGES ARE KEPT IS SAID
 * ONLY WHERE IT IS TRUE OF EVERYTHING THE LIST HOLDS: a page whose list has public rooms says nothing of it here (a
 * room's messages are read by whoever joins it; that a room is public is said by its picture).
 */
export const Nothing = () => {
    const { rooms } = useChat();
    return (
        <div className="nothing" data-testid="nothing">
            <MessageCircle aria-hidden />
            <p>Choose a conversation, or start a new one.</p>
            {!rooms && <p className="muted small">Messages are sealed on this device to the chat keys of the people in the conversation. No node can read them.</p>}
        </div>
    );
};
