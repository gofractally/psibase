// About a community: what it is, who runs it, and the way out.
import { Globe, Lock, Mail, Users } from "lucide-react";
import { useState } from "react";
import { useNavigate } from "react-router-dom";

import { Glyph, Page, Pill } from "@/components/bits";
import { JoinBanner } from "@/components/join";
import { Avatar, Who } from "@/components/people";
import { useHere } from "@/hooks/use-community";
import { useCommand, useForum } from "@/hooks/use-forum";
import { ROLE_NAME, count, day } from "@/lib/format";
import { Button } from "@shared/shadcn/ui/button";

export const AboutPage = () => {
    const here = useHere();
    const { plugin } = useForum();
    const navigate = useNavigate();
    const { run, pending } = useCommand();
    const [leaving, setLeaving] = useState(false);
    const c = here.community;
    return (
        <Page className="max-w-[720px]">
            <JoinBanner here={here} />
            <div className="flex items-center gap-2.5">
                <Glyph of={c} size={64} />
                <div>
                    <h1 className="text-[22px] font-semibold">{c.name}</h1>
                    <span className="text-muted-foreground font-mono">
                        {window.location.host}/c/{c.slug}
                    </span>
                </div>
            </div>
            <p className="my-3.5 text-[15px]">{c.description}</p>
            <div className="flex flex-wrap items-center gap-2.5">
                <Pill>
                    {c.members_only ? <Lock /> : <Globe />}
                    {c.members_only ? "Members only: topics are shown to members" : "Public: anyone can read"}
                </Pill>
                <Pill>
                    {c.invite_only ? <Mail /> : <Users />}
                    {c.invite_only ? "Invite only" : "Anyone may join"}
                </Pill>
            </div>
            <p className="text-muted-foreground my-3.5">
                Started {day(c.created)} by <Who account={c.owner} /> · <span className="tabular-nums">{count(c.members)}</span> members ·{" "}
                <span className="tabular-nums">{count(c.topics)}</span> topics · <span className="tabular-nums">{count(c.posts)}</span> posts
            </p>
            <h3 className="mt-5 font-semibold">Staff</h3>
            <div className="mt-2 flex flex-wrap items-center gap-4">
                {here.view.staff.map((m) => (
                    <div key={m.no} className="flex items-center gap-2.5">
                        <Avatar account={m.account} size={30} />
                        <div>
                            <Who account={m.account} />
                            <div className="text-muted-foreground text-xs">
                                {ROLE_NAME[m.role]}
                                {m.account === c.owner && " · owner"}
                            </div>
                        </div>
                    </div>
                ))}
            </div>
            {here.isMember && !here.isOwner && (
                <div className="mt-7 flex items-center gap-2.5">
                    {leaving ? (
                        <>
                            <span>Leave {c.name}?</span>
                            <Button
                                variant="destructive"
                                disabled={pending}
                                onClick={() =>
                                    void run(() => plugin.call("leave", { community: c.id })).then((sent) => {
                                        if (sent.ok) navigate("/");
                                    })
                                }
                            >
                                {pending ? "Leaving…" : "Leave"}
                            </Button>
                            <Button variant="outline" onClick={() => setLeaving(false)}>
                                Stay
                            </Button>
                        </>
                    ) : (
                        <Button variant="destructive" onClick={() => setLeaving(true)}>
                            Leave community
                        </Button>
                    )}
                </div>
            )}
        </Page>
    );
};
