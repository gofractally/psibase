// Review: the posts members flagged, and the log of what staff did.
import { Flag as FlagIcon } from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "react-router-dom";

import { Account } from "@/components/account";
import { Card, ListFoot, Page, Pill } from "@/components/bits";
import { type Here, useHere } from "@/hooks/use-community";
import { useConnection } from "@/hooks/use-connection";
import { useCommand, useForum, useVersion } from "@/hooks/use-forum";
import { ROLE_NAME, ago, day } from "@/lib/format";
import type { Flag, LogEntry } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";

const REASON: Record<number, string> = { 1: "Spam", 2: "Off topic", 3: "Inappropriate", 4: "Something else" };

const Flagged = ({ flag, here }: { flag: Flag; here: Here }) => {
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const on = { community: here.community.id, topic: flag.topic, post: flag.post };
    const to = `${here.base}/t/${flag.topic}/${flag.post}`;
    return (
        <Card className="mt-3 p-3.5" data-testid="flag">
            <div className="flex flex-wrap items-center gap-2.5">
                <Pill tone="warn">
                    <FlagIcon />
                    {REASON[flag.reason] ?? "Flagged"}
                </Pill>
                <span className="text-muted-foreground">
                    flagged by <Account name={flag.reporter.account} /> · {ago(flag.time)} ago · post {flag.post} of{" "}
                    <Link to={to} className="underline">
                        {flag.title}
                    </Link>
                </span>
            </div>
            <div className="mt-2 flex flex-wrap items-center gap-2">
                <Button asChild size="sm" variant="outline">
                    <Link to={to}>Read the post</Link>
                </Button>
                <Button size="sm" variant="outline" disabled={pending} onClick={() => void run(() => plugin.call("resolve_flags", on))}>
                    Keep post, dismiss flag
                </Button>
                <Button size="sm" variant="outline" disabled={pending} onClick={() => void run(() => plugin.call("hide_post", { ...on, hidden: true }))}>
                    Hide post
                </Button>
                {pending && <span className="text-muted-foreground text-xs">Sent, waiting for a block…</span>}
            </div>
        </Card>
    );
};

/** A staff action, in words. Every account in it goes through <Account>. */
const told = (e: LogEntry, base: string): ReactNode => {
    const actor = <Account name={e.actor.account} />;
    const target = e.target.account ? <Account name={e.target.account} /> : "a member";
    const post = e.topic ? (
        <Link to={`${base}/t/${e.topic}${e.post && e.kind !== 6 ? `/${e.post}` : ""}`} className="underline">
            {e.kind === 6 ? `topic ${e.topic}` : `post ${e.post} of topic ${e.topic}`}
        </Link>
    ) : (
        "a post"
    );
    switch (e.kind) {
        case 1:
            return <>{actor} hid {post} by {target}</>;
        case 2:
            return <>{actor} silenced {target}</>;
        case 3:
            return <>{actor} banned {target}</>;
        case 4:
            return <>{actor} lifted the ban on {target}</>;
        case 5:
            return <>{actor} made {target} {ROLE_NAME[e.post] === "admin" ? "an" : "a"} {ROLE_NAME[e.post] ?? "member"}</>;
        case 6:
            return <>{actor} changed the pinned, closed or unlisted state of {post}</>;
        case 7:
            return <>{actor} showed {post} by {target} again</>;
        case 8:
            return <>{actor} resolved the flags on {post}</>;
        case 9:
            return <>{actor} ended the silence of {target}</>;
        case 10:
            return <>{actor} handed the community on to {target}</>;
        default:
            return <>{actor} acted as staff</>;
    }
};

export const ReviewPage = () => {
    const here = useHere();
    const { plugin, user } = useForum();
    const community = here.community.id;
    const version = useVersion("changed,membership_changed,settings_changed", community);
    const queue = useConnection(here.isStaff ? (page) => plugin.call("review_queue", { community, page }) : null, {
        key: `review:${community}:${user}`,
        size: 20,
        version,
    });
    const log = useConnection(here.isStaff ? (page) => plugin.call("staff_log", { community, page }) : null, {
        key: `log:${community}:${user}`,
        size: 20,
        version,
    });
    if (!here.isStaff) return <Page className="text-muted-foreground">Staff only.</Page>;
    return (
        <Page className="max-w-[820px]">
            <h1 className="text-xl font-semibold">Review queue</h1>
            {queue.nodes.map((flag) => (
                <Flagged key={`${flag.topic}.${flag.post}.${flag.reporter.no}`} flag={flag} here={here} />
            ))}
            <ListFoot listing={queue} empty="Nothing is waiting." />
            <h3 className="mt-[26px] font-semibold">Staff log</h3>
            <table className="mt-1.5 w-full border-collapse text-[13px]" data-testid="staff-log">
                <tbody>
                    {log.nodes.map((e) => (
                        <tr key={e.seq}>
                            <td className="border-b px-2.5 py-[7px]">{told(e, here.base)}</td>
                            <td className="text-muted-foreground border-b px-2.5 py-[7px] text-right tabular-nums">{day(e.time)}</td>
                        </tr>
                    ))}
                </tbody>
            </table>
            <ListFoot listing={log} empty="No staff actions yet." />
        </Page>
    );
};
