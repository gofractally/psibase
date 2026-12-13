// THE FRAME OF EVERY SCREEN.
//
// A wide frame: the list at the side, with the ways to a new message and a
// new group at its top (and Chat's own settings), and the open conversation beside it. A phone
// (the dock's "narrow", 700 px or less): ONE pane at a time, and the
// navigation as a bar at the bottom of the frame, clear of the device's
// own strip; inside a conversation the bar gives way to the composer and
// the way back is the conversation's own first button (a PWA has no
// browser Back).
//
// A CALL (components/calls.tsx) is a bar above the panes while something
// else is looked at, and its own screen over the conversation's pane.
//
// INSIDE THE DOCK NO BAR IS DRAWN HERE: the one bar is the dock's (the
// network, which app, the account). On a page of its own a thin line says
// which app this is and who is signed in (lib/own-chrome.ts).
import { MessageCircle, MessageSquarePlus, Settings, UsersRound } from "lucide-react";
import { useState } from "react";
import { Link, Outlet, useLocation } from "react-router-dom";

import { Account } from "@/components/account";
import { Calls } from "@/components/calls";
import { useChat, useConversations } from "@/hooks/use-chat";
import { ownHeader } from "@/lib/own-chrome";
import { ConversationList } from "@/pages/list";

export const Shell = () => {
    const { narrow, user, ownTab, behind } = useChat();
    const { pathname } = useLocation();
    const list = useConversations();
    /** Where a call's own screen is drawn: over the conversation's pane (a phone: over the whole frame). */
    const [over, setOver] = useState<HTMLElement | null>(null);
    const atList = pathname === "/";
    const inConversation = pathname.startsWith("/c/");
    const unread = list.lines.reduce((n, line) => n + (line.request ? 0 : line.unread), 0);
    const requests = list.lines.filter((line) => line.request).length;
    return (
        <div className="chat" data-testid="shell" data-narrow={narrow ? "1" : "0"}>
            {ownHeader(ownTab) && (
                <header className="own-header" data-testid="own-header">
                    <b>Chat</b>
                    <span className="grow" />
                    <Account name={user} />
                </header>
            )}
            {behind && (
                <p role="status" className="behind">
                    {behind}
                </p>
            )}
            <Calls over={over} />
            <div className="panes">
                <div className="call-over" ref={setOver} />
                {(!narrow || atList) && (
                    <aside className="side" data-testid="pane-list">
                        <div className="side-top">
                            <h1>Chats</h1>
                            {!narrow && (
                                <nav aria-label="Chat" className="side-nav">
                                    <Link to="/new" className="icon-btn" title="New message" aria-label="New message" data-testid="nav-new">
                                        <MessageSquarePlus aria-hidden />
                                    </Link>
                                    <Link to="/new-group" className="icon-btn" title="New group" aria-label="New group" data-testid="nav-new-group">
                                        <UsersRound aria-hidden />
                                    </Link>
                                </nav>
                            )}
                            {/* (Chat's own settings: at the top of the list, wide or narrow.) */}
                            <Link to="/settings" className="icon-btn" title="Settings" aria-label="Settings" data-testid="nav-settings">
                                <Settings aria-hidden />
                            </Link>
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
                </nav>
            )}
        </div>
    );
};

/** What the side of the list shows when no conversation is open (a wide frame only). */
export const Nothing = () => (
    <div className="nothing" data-testid="nothing">
        <MessageCircle aria-hidden />
        <p>Choose a conversation, or start a new one.</p>
        <p className="muted small">Messages are sealed on this device to the keys of the people in the conversation. No node can read them.</p>
    </div>
);
