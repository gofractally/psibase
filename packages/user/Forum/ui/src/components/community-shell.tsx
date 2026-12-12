// A community's frame: it reads the community once for every screen of it,
// draws its navigation, and shows the closed door to whoever may not read.
//
// THE NAVIGATION IS IN THE PAGE, not in a bar (inside the dock the page has
// no header: lib/own-chrome.ts `ownHeader`). On a wide screen: the side
// list, with the community's name and Topics / Members / About / Review at
// its top, then the way back to every community. On a phone: the
// community's name as the first line of the page, and those sections as a
// tab bar at the bottom of the frame, 49 pt high, an icon over a 10 pt
// label, above whatever the device keeps at the bottom.
import { ChevronLeft, Flag, Info, List, Lock, Mail, Settings, Users } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { Link, Outlet, useLocation, useMatch, useParams, useSearchParams } from "react-router-dom";

import { Card, Glyph, Page, Pill } from "@/components/bits";
import { DeclineButton, JoinButton } from "@/components/join";
import { FramedNotices } from "@/components/layout";
import { type Here, HereContext, hereOf } from "@/hooks/use-community";
import { useForum, useRead, useVersion } from "@/hooks/use-forum";
import { count } from "@/lib/format";
import { ownHeader } from "@/lib/own-chrome";
import { ownsTab } from "@psibase/common-lib";
import { cn } from "@shared/lib/utils";

const Item = ({ to, on, children }: { to: string; on: boolean; children: ReactNode }) => (
    <Link
        to={to}
        aria-current={on ? "page" : undefined}
        className={cn(
            "text-muted-foreground hover:bg-muted hover:text-foreground flex items-center gap-[9px] rounded-[9px] px-[9px] py-1.5 [&>svg]:size-4 [&>svg]:shrink-0",
            on && "bg-muted text-foreground font-semibold",
        )}
    >
        {children}
    </Link>
);

const Section = ({ children }: { children: ReactNode }) => (
    <div className="text-muted-foreground mx-2 mb-1.5 mt-[18px] text-[11px] font-semibold uppercase tracking-wider">{children}</div>
);

/** Which section of the community the address is in ("": its topics; "t": a topic), and the category asked for. */
const useSection = (here: Here) => {
    const { pathname } = useLocation();
    const [query] = useSearchParams();
    const rest = pathname.slice(here.base.length).replace(/^\//, "").split("/")[0];
    return { rest, cat: rest === "" ? Number(query.get("cat")) || 0 : 0 };
};

/** The way back to every community, where no header gives one (inside the dock). */
const AllCommunities = ({ className }: { className?: string }) =>
    ownHeader(ownsTab()) ? null : (
        <Link to="/" data-testid="all-communities" className={cn("text-muted-foreground hover:text-foreground flex min-h-[44px] items-center gap-1 px-[9px] md:min-h-0 md:py-1.5 [&>svg]:size-4", className)}>
            <ChevronLeft />
            All communities
        </Link>
    );

const Side = ({ here }: { here: Here }) => {
    const { base, community } = here;
    const { rest, cat } = useSection(here);
    return (
        <aside className="bg-card/40 hidden border-r px-3 py-4 md:block" data-testid="side">
            <div className="flex items-center gap-1 pb-2.5 pt-1">
                <Link to={base} className="flex min-w-0 flex-1 items-center gap-2.5 px-2">
                    <Glyph of={community} size={36} />
                    <b className="text-[14.5px] leading-tight">{community.name}</b>
                </Link>
                <FramedNotices />
            </div>
            <Item to={base} on={(rest === "" && !cat) || rest === "t"}>
                <List />
                Topics
            </Item>
            <Item to={`${base}/members`} on={rest === "members"}>
                <Users />
                Members
                <span className="ml-auto text-xs tabular-nums">{count(community.members)}</span>
            </Item>
            <Item to={`${base}/about`} on={rest === "about"}>
                <Info />
                About
            </Item>
            {here.isStaff && (
                <Item to={`${base}/review`} on={rest === "review"}>
                    <Flag />
                    Review
                </Item>
            )}
            <AllCommunities />
            {here.categories.length > 0 && <Section>Categories</Section>}
            {here.categories.map((c) => (
                <Item key={c.id} to={`${base}?cat=${c.id}`} on={cat === c.id}>
                    <i className="size-[9px] shrink-0 rounded-[2px]" style={{ background: `hsl(${c.hue} 60% 50%)` }} />
                    {c.name}
                    <span className="ml-auto text-xs tabular-nums">{count(c.topics)}</span>
                </Item>
            ))}
            {here.isAdmin && (
                <>
                    <Section>Staff</Section>
                    <Item to={`${base}/settings`} on={rest === "settings"}>
                        <Settings />
                        Settings
                    </Item>
                </>
            )}
        </aside>
    );
};

/** A phone: the community's name is the first line of the page (with the way back, and what a header would hold). */
const NameLine = ({ here }: { here: Here }) => {
    const { base, community } = here;
    return (
        <div className="flex items-center gap-1 px-3.5 pt-1 md:hidden" data-testid="community-line">
            <Link to="/" aria-label="All communities" className="text-muted-foreground -ml-2.5 grid size-[44px] shrink-0 place-items-center">
                <ChevronLeft className="size-6" />
            </Link>
            <Link to={base} className="flex min-h-[44px] min-w-0 flex-1 items-center gap-2">
                <Glyph of={community} size={28} />
                <b className="truncate text-[17px]">{community.name}</b>
            </Link>
            {here.isAdmin && (
                <Link to={`${base}/settings`} aria-label="Settings" className="text-muted-foreground grid size-[44px] shrink-0 place-items-center">
                    <Settings className="size-5" />
                </Link>
            )}
            <FramedNotices />
        </div>
    );
};

/** A phone: the community's sections as a tab bar at the bottom of the frame. */
const Tabs = ({ here }: { here: Here }) => {
    const { base } = here;
    const { rest } = useSection(here);
    const tab = (to: string, on: boolean, icon: ReactNode, label: string) => (
        <Link
            to={to}
            aria-current={on ? "page" : undefined}
            className={cn(
                "text-muted-foreground flex h-full min-w-[44px] flex-1 flex-col items-center justify-center gap-0.5 text-[10px] font-medium leading-none [&>svg]:size-[22px]",
                on && "text-foreground",
            )}
        >
            {icon}
            {label}
        </Link>
    );
    return (
        <nav
            aria-label="Sections"
            data-testid="tabs"
            className="bg-background fixed inset-x-0 bottom-0 z-20 flex h-[calc(49px+env(safe-area-inset-bottom))] border-t pb-[env(safe-area-inset-bottom)] md:hidden"
        >
            {tab(base, rest === "" || rest === "t", <List />, "Topics")}
            {tab(`${base}/members`, rest === "members", <Users />, "Members")}
            {tab(`${base}/about`, rest === "about", <Info />, "About")}
            {here.isStaff && tab(`${base}/review`, rest === "review", <Flag />, "Review")}
        </nav>
    );
};

/** A members-only community, to someone who is not a member: what it is and how to join. */
const Locked = ({ here }: { here: Here }) => {
    const { user } = useForum();
    const { community } = here;
    return (
        <Page>
            <AllCommunities className="-ml-[9px]" />
            <Card className="mx-auto my-[60px] max-w-[520px] p-7 text-center" data-testid="locked">
                <Glyph of={community} size={64} className="mx-auto mb-3.5" />
                <h1 className="text-xl font-semibold">{community.name}</h1>
                <p className="text-muted-foreground my-3">{community.description}</p>
                <p className="my-3">
                    <Lock className="mr-1 inline size-4 align-[-3px]" />
                    This community is <b>members only</b>. Its topics are shown to members.
                </p>
                <p className="text-muted-foreground my-3 tabular-nums">{count(community.members)} members</p>
                {user === undefined ? null : !user ? (
                    <span className="text-muted-foreground">Sign in to continue.</span>
                ) : here.banned ? (
                    <span className="text-muted-foreground">Your account is banned from this community.</span>
                ) : here.invited ? (
                    <div className="flex flex-col items-center gap-3">
                        <p>You are invited to join.</p>
                        <div className="flex gap-2">
                            <DeclineButton here={here} />
                            <JoinButton here={here} />
                        </div>
                    </div>
                ) : community.invite_only ? (
                    <Pill>
                        <Mail />
                        Joining is by invitation: ask a member to invite you, or open an invite link
                    </Pill>
                ) : (
                    <JoinButton here={here} size="default" />
                )}
            </Card>
        </Page>
    );
};

export const CommunityShell = () => {
    const { slug = "" } = useParams();
    const { plugin, user } = useForum();
    const joining = useMatch("/c/:slug/join");
    // Until the community's number is known every community's events count; then only its own.
    const [id, setId] = useState<number>();
    const version = useVersion("changed,settings_changed,membership_changed,local_changed", id);
    const { value: view, error, loading } = useRead(() => plugin.call("community", { slug }), `community:${slug}:${user}`, version);
    useEffect(() => setId(view?.community.id), [view]);
    const here = useMemo(() => (view ? hereOf(view) : null), [view]);

    if (error)
        return (
            <Page>
                <p role="alert" className="text-destructive">
                    {error}
                </p>
            </Page>
        );
    if (loading || view === undefined) return <Page className="text-muted-foreground">Loading…</Page>;
    if (!here)
        return (
            <Page className="text-muted-foreground">
                <AllCommunities className="-ml-[9px]" />
                No such community.
            </Page>
        );
    return (
        <HereContext.Provider value={here}>
            {joining ? (
                <Outlet />
            ) : !here.view.readable ? (
                <Locked here={here} />
            ) : (
                <div className="flex flex-1 flex-col max-md:pb-[calc(49px+env(safe-area-inset-bottom))] md:grid md:grid-cols-[232px_minmax(0,1fr)]">
                    <Side here={here} />
                    <NameLine here={here} />
                    <Outlet />
                    <Tabs here={here} />
                </div>
            )}
        </HereContext.Provider>
    );
};
