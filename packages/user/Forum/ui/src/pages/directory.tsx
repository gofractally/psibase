// The directory: the visitor's communities, the invitations that wait, and others to discover.
import { Globe, Lock, Mail, Plus, Users } from "lucide-react";
import { Link } from "react-router-dom";

import { Banner, Card, Glyph, ListFoot, Page, Pill } from "@/components/bits";
import { FramedNotices } from "@/components/layout";
import { useConnection } from "@/hooks/use-connection";
import { useForum, useVersion } from "@/hooks/use-forum";
import { ROLE_NAME, count } from "@/lib/format";
import { type Community, type Membership, STANDING } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";

const CommunityCard = ({ community: c, mine }: { community: Community; mine?: Membership }) => (
    <Link to={`/c/${c.slug}`} data-testid="community-card">
        <Card className="hover:border-ring flex h-full flex-col gap-2.5 p-4">
            <div className="flex items-center gap-2.5">
                <Glyph of={c} size={44} />
                <div className="min-w-0">
                    <h3 className="text-base font-semibold">{c.name}</h3>
                    <span className="text-muted-foreground font-mono text-xs">/c/{c.slug}</span>
                </div>
            </div>
            <p className="text-muted-foreground flex-1 text-[13px]">{c.description}</p>
            <div className="flex flex-wrap items-center gap-1.5">
                <Pill>
                    {c.members_only ? <Lock /> : <Globe />}
                    {c.members_only ? "Members only" : "Public"}
                </Pill>
                <Pill>
                    {c.invite_only ? <Mail /> : <Users />}
                    {c.invite_only ? "Invite only" : "Anyone may join"}
                </Pill>
                <span className="flex-1" />
                <span className="text-muted-foreground text-[12.5px] tabular-nums">
                    {count(c.members)} members · {count(c.posts)} posts
                </span>
            </div>
            {mine && <Joined mine={mine} />}
        </Card>
    </Link>
);

const Joined = ({ mine }: { mine: Membership }) => (
    <Pill tone="staff" className="self-start">
        Joined{mine.role ? ` · ${ROLE_NAME[mine.role]}` : ""}
    </Pill>
);

/** A community of the visitor's that is not among the communities read so far: what the membership itself says. */
const MembershipCard = ({ mine }: { mine: Membership }) => (
    <Link to={`/c/${mine.slug}`} data-testid="community-card">
        <Card className="hover:border-ring flex h-full flex-col gap-2.5 p-4">
            <div className="flex items-center gap-2.5">
                <Glyph of={mine} size={44} />
                <div className="min-w-0">
                    <h3 className="text-base font-semibold">{mine.name}</h3>
                    <span className="text-muted-foreground font-mono text-xs">/c/{mine.slug}</span>
                </div>
            </div>
            <span className="flex-1" />
            <Joined mine={mine} />
        </Card>
    </Link>
);

const Heading = ({ children }: { children: string }) => (
    <h2 className="text-muted-foreground text-[13px] font-semibold uppercase tracking-wider">{children}</h2>
);

export const Directory = () => {
    const { plugin, user } = useForum();
    const version = useVersion("settings_changed,membership_changed");
    // Not before it is known who is signed in (`user` undefined: the plugin is starting and would only hold the read):
    // the list is the same for everybody, but read as nobody and then again as the user it was two round trips.
    const all = useConnection(user === undefined ? null : (page) => plugin.call("communities", { page }), { key: `communities:${user}`, size: 24, version });
    // (The same page the bar asks for, components/layout.tsx: asked at once, the two are one request.)
    const mine = useConnection(user ? (page) => plugin.call("my_communities", { page }) : null, {
        key: `mine:${user}`,
        size: 30,
        version,
    });
    const invitations = mine.nodes.filter((m) => m.standing === STANDING.invited);
    const joined = mine.nodes.filter((m) => m.standing === STANDING.ok || m.standing === STANDING.silenced);
    const place = new Map(mine.nodes.map((m) => [m.community, m]));
    const read = new Map(all.nodes.map((c) => [c.id, c]));
    const others = all.nodes.filter((c) => !joined.some((m) => m.community === c.id));
    return (
        <Page>
            <div className="mb-[18px] flex items-center gap-2.5">
                <div>
                    <h1 className="text-2xl font-semibold tracking-tight">Communities</h1>
                    <div className="text-muted-foreground">Each community is its own forum, run by the people who started it.</div>
                </div>
                <span className="flex-1" />
                <FramedNotices />
                <Button asChild size="lg">
                    <Link to="/new">
                        <Plus />
                        New community
                    </Link>
                </Button>
            </div>
            {invitations.map((m) => (
                <Banner key={m.community}>
                    <Mail />
                    <span>
                        You are invited to <b>{m.name}</b>
                    </span>
                    <span className="flex-1" />
                    <Button asChild size="sm" variant="outline">
                        <Link to={`/c/${m.slug}`}>View</Link>
                    </Button>
                </Banner>
            ))}
            {joined.length > 0 && (
                <>
                    <Heading>Your communities</Heading>
                    <div className="mb-[26px] mt-2.5 grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3.5">
                        {joined.map((m) => {
                            const c = read.get(m.community);
                            return c ? <CommunityCard key={m.community} community={c} mine={m} /> : <MembershipCard key={m.community} mine={m} />;
                        })}
                    </div>
                    {mine.hasMore && (
                        <div className="-mt-3 mb-6">
                            <Button variant="outline" size="sm" disabled={mine.busy !== null} onClick={mine.more}>
                                Show more of yours
                            </Button>
                        </div>
                    )}
                </>
            )}
            <Heading>{joined.length ? "Discover" : "All communities"}</Heading>
            <div className="mt-2.5 grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3.5">
                {others.map((c) => (
                    <CommunityCard key={c.id} community={c} mine={place.get(c.id)?.standing === STANDING.invited ? undefined : place.get(c.id)} />
                ))}
            </div>
            <ListFoot
                listing={{ ...all, loading: all.loading || user === undefined, nodes: others }}
                empty={all.nodes.length ? "You have joined every community shown so far." : "No communities yet. Start the first one."}
            />
        </Page>
    );
};
