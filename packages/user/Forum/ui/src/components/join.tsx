// Joining, accepting and declining: the commands and the words around them.
import { Info, Mail, Users } from "lucide-react";

import { Banner } from "@/components/bits";
import { type Here } from "@/hooks/use-community";
import { useCommand, useForum } from "@/hooks/use-forum";
import { day } from "@/lib/format";
import { Button } from "@shared/shadcn/ui/button";

/** Join, or accept an invitation: whichever this visitor can do; nothing if neither. */
export const JoinButton = ({ here, size = "sm" }: { here: Here; size?: "sm" | "default" }) => {
    const { plugin, user } = useForum();
    const { run, pending } = useCommand();
    const community = here.community.id;
    if (!user || here.isMember || here.banned) return null;
    if (here.invited)
        return (
            <Button size={size} disabled={pending} onClick={() => void run(() => plugin.call("accept_invite", { community }))}>
                {pending ? "Joining…" : "Accept invitation"}
            </Button>
        );
    if (here.community.invite_only) return null;
    return (
        <Button size={size} disabled={pending} onClick={() => void run(() => plugin.call("join", { community }))}>
            {pending ? "Joining…" : "Join community"}
        </Button>
    );
};

export const DeclineButton = ({ here }: { here: Here }) => {
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    return (
        <Button
            size="sm"
            variant="outline"
            disabled={pending}
            onClick={() => void run(() => plugin.call("decline_invite", { community: here.community.id }))}
        >
            Decline
        </Button>
    );
};

/** What a visitor is told at the top of a community they can read. */
export const JoinBanner = ({ here }: { here: Here }) => {
    const { user } = useForum();
    if (user === undefined) return null;
    if (!user)
        return (
            <Banner>
                <Info />
                <span>Sign in to join and take part.</span>
            </Banner>
        );
    if (here.banned)
        return (
            <Banner tone="warn">
                <Info />
                <span>Your account is banned from this community.</span>
            </Banner>
        );
    if (here.isMember)
        return here.silencedUntil ? (
            <Banner tone="warn">
                <Info />
                <span>
                    A moderator has silenced your account here until <b>{day(here.silencedUntil)}</b>. You can read, but not post or
                    like.
                </span>
            </Banner>
        ) : null;
    if (here.invited)
        return (
            <Banner tone="warn">
                <Mail />
                <span>You are invited to join.</span>
                <span className="flex-1" />
                <DeclineButton here={here} />
                <JoinButton here={here} />
            </Banner>
        );
    if (here.community.invite_only)
        return (
            <Banner>
                <Mail />
                <span>
                    Joining is by invitation.{" "}
                    {!here.community.members_only && "You can read everything; to post, ask a member to invite you."}
                </span>
            </Banner>
        );
    return (
        <Banner>
            <Users />
            <span>Join to post, reply and like.</span>
            <span className="flex-1" />
            <JoinButton here={here} />
        </Banner>
    );
};
