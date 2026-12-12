// The frame of every screen: on a page of its own, the bar across the top
// (the forum's name, the notifications, the account); inside the dock NO
// bar (lib/own-chrome.ts `ownHeader`: the one bar there is the dock's), and
// the notifications are in the page (`FramedNotices`). And a line when what
// is shown may be behind.
import { Bell, Globe, MessagesSquare } from "lucide-react";
import { useEffect, useState } from "react";
import { Link, Outlet, useLocation } from "react-router-dom";

import { Account } from "@/components/account";
import { Tab } from "@/components/bits";
import { Avatar } from "@/components/people";
import { useConnection } from "@/hooks/use-connection";
import { useForum, useVersion } from "@/hooks/use-forum";
import { ago } from "@/lib/format";
import { ownChrome, ownHeader } from "@/lib/own-chrome";
import { type Membership, NOTICE, STANDING, onFixture } from "@/plugin";
import { ownsTab } from "@psibase/common-lib";
import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@shared/shadcn/ui/popover";

const SAID: Record<number, string> = {
    [NOTICE.reply]: "replied to you in",
    [NOTICE.mention]: "mentioned you in",
    [NOTICE.like]: "liked your post in",
    [NOTICE.staff]: "acted as staff on your post in",
};

/** One community's notifications, newest first, a few at a time. */
const Notices = ({ of, close }: { of: Membership; close: () => void }) => {
    const { plugin } = useForum();
    const community = of.community;
    const unseen = of.unseen > 0;
    // Read again when the chain says there are more; not when this device marks them seen,
    // so that what was new when the menu opened stays marked while it is open.
    const version = useVersion("noticed", of.community);
    const list = useConnection((page) => plugin.call("notifications", { community: of.community, page }), {
        key: `notices:${of.community}`,
        size: 5,
        version,
    });
    // Shown: they are seen, on this device (no transaction). After the read, so that it says which were new.
    const shown = !list.loading && !list.error;
    useEffect(() => {
        if (shown && unseen) void plugin.call("mark_seen", { community }).catch(() => undefined);
    }, [plugin, community, shown, unseen]);
    if (!list.nodes.length) return null;
    return (
        <div>
            <small className="text-muted-foreground block px-2.5 pb-0.5 pt-1.5 text-[11px] uppercase tracking-wider">{of.name}</small>
            {list.nodes.map((n) => (
                <Link
                    key={n.seq}
                    to={`/c/${of.slug}/t/${n.topic}/${n.post}`}
                    onClick={close}
                    className="hover:bg-muted flex items-start gap-[9px] rounded-lg px-2.5 py-[7px]"
                >
                    <Avatar account={n.actor.account} size={26} card={false} />
                    <span className="min-w-0">
                        <Account name={n.actor.account} /> {SAID[n.kind] ?? "did something in"} <b>{n.title}</b>
                        <br />
                        <span className="text-muted-foreground text-xs">
                            {ago(n.time)}
                            {!n.seen && <span className="text-new font-semibold"> · new</span>}
                        </span>
                    </span>
                </Link>
            ))}
            {list.hasMore && (
                <button type="button" className="text-muted-foreground hover:text-foreground px-2.5 py-1 text-xs" onClick={list.more}>
                    Earlier in {of.name}
                </button>
            )}
        </div>
    );
};

const NoticeMenu = () => {
    const { plugin, user } = useForum();
    const version = useVersion("noticed,membership_changed,local_changed");
    const mine = useConnection(user ? (page) => plugin.call("my_communities", { page }) : null, {
        key: `mine:${user}`,
        size: 30,
        version,
    });
    /** The communities whose notifications the open menu shows: fixed when it opens. */
    const [open, setOpen] = useState<Membership[] | null>(null);
    if (!user) return null;
    const joined = mine.nodes.filter((m) => m.standing !== STANDING.invited && m.standing !== STANDING.banned);
    // The sum of what the plugin counted for each community of the page read.
    const unseen = joined.reduce((n, m) => n + m.unseen, 0);
    const toggle = (to: boolean) => {
        if (!to) return setOpen(null);
        const fresh = joined.filter((m) => m.unseen > 0);
        // (Each list marks its community seen once it is shown: <Notices>.)
        setOpen(fresh.length ? fresh : joined.slice(0, 5));
    };
    return (
        <Popover open={open !== null} onOpenChange={toggle}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    title="Notifications"
                    aria-label={unseen ? `Notifications: ${unseen} new` : "Notifications"}
                    className="hover:bg-muted relative grid size-[34px] shrink-0 place-items-center rounded-full border max-md:size-[44px]"
                >
                    <Bell className="size-4" />
                    {unseen > 0 && (
                        <span className="bg-new absolute -right-[3px] -top-[3px] grid h-4 min-w-4 place-items-center rounded-full px-1 text-[10px] font-bold text-white">
                            {unseen > 9 ? "9+" : unseen}
                        </span>
                    )}
                </button>
            </PopoverTrigger>
            {open && (
                <PopoverContent align="end" className="max-h-[70vh] w-[380px] overflow-auto p-1.5 text-sm">
                    <small className="text-muted-foreground block px-2.5 pb-0.5 pt-1.5 text-[11px] uppercase tracking-wider">
                        Notifications
                    </small>
                    {open.map((m) => (
                        <Notices key={m.community} of={m} close={() => setOpen(null)} />
                    ))}
                    {open.length === 0 && <div className="text-muted-foreground p-2.5">Nothing yet.</div>}
                    {mine.hasMore && <div className="text-muted-foreground p-2.5 text-xs">Communities further down your list are not shown here.</div>}
                </PopoverContent>
            )}
        </Popover>
    );
};

/**
 * The notifications, where the page has no header to hold them (inside the dock): a page puts this beside its own
 * first line. On a page of its own it is nothing: the header has them.
 */
export const FramedNotices = () => (ownHeader(ownsTab()) ? null : <NoticeMenu />);

/** Who is signed in, and the rounds of signing in and out: the network's own menu. */
const Who = () => {
    const { user } = useForum();
    const { mutate: signIn } = useConnectAccount();
    if (user === undefined) return null;
    // (The dev fixture has no network to sign in to.)
    if (onFixture()) return user ? <Avatar account={user} size={32} card={false} /> : <span className="text-muted-foreground">Not signed in</span>;
    // (Inside the dock neither is shown: the account and its rounds are the dock's. lib/own-chrome.ts.)
    const shows = ownChrome(user, ownsTab());
    if (shows === "none") return null;
    return shows === "menu" ? (
        <AccountMenu />
    ) : (
        <Button size="sm" variant="outline" data-dock-hide="" onClick={() => signIn()}>
            Sign in
        </Button>
    );
};

export const Layout = () => {
    const { state } = useForum();
    const { pathname } = useLocation();
    const behind = state.status === "stale" || state.status === "not live";
    return (
        <div className="bg-background text-foreground flex min-h-svh w-full flex-col text-sm">
            {ownHeader(ownsTab()) && (
                <header className="bg-background sticky top-0 z-20 flex h-14 shrink-0 items-center gap-2.5 border-b px-5" data-testid="own-header">
                    <Link to="/" className="mr-1.5 flex items-center gap-2 whitespace-nowrap text-[15px] font-bold">
                        <i className="bg-primary text-primary-foreground grid size-[26px] place-items-center rounded-lg">
                            <MessagesSquare className="size-4" />
                        </i>
                        Forum
                    </Link>
                    <Tab to="/" on={pathname === "/" || pathname.startsWith("/c/") || pathname === "/new"}>
                        <Globe />
                        Communities
                    </Tab>
                    <span className="flex-1" />
                    <NoticeMenu />
                    <Who />
                </header>
            )}
            {behind && (
                <p role="status" className="border-warn/40 text-warn border-b px-5 py-2 text-[13px]">
                    {state.status === "stale"
                        ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
                        : `What is shown is not being kept current: ${state.reason}.`}
                </p>
            )}
            <div className="flex flex-1 flex-col">
                <Outlet />
            </div>
        </div>
    );
};

