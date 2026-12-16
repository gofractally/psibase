// Members: who is here, in the order they joined, with their roles and
// counters; the staff's actions; invitations.
import { Mail, Shield } from "lucide-react";
import { useState } from "react";

import { Account } from "@/components/account";
import { Hint, ListFoot, Page, Pill, Td, Th } from "@/components/bits";
import { Avatar, Who } from "@/components/people";
import { type Here, useHere } from "@/hooks/use-community";
import { useConnection } from "@/hooks/use-connection";
import { useCommand, useForum, useVersion } from "@/hooks/use-forum";
import { ROLE_NAME, ago, count } from "@/lib/format";
import { joinLink } from "@/lib/handed-link";
import { INVITE_WORDS, quietProps } from "@/lib/quiet";
import { type Member, ROLE } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@shared/shadcn/ui/dropdown-menu";
import { Input } from "@shared/shadcn/ui/input";
import { toast } from "@shared/shadcn/ui/sonner";

/** What staff may do to one member. An admin appoints; a moderator silences and bans members. */
const StaffActions = ({ member, here }: { member: Member; here: Here }) => {
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const community = here.community.id;
    const account = member.account;
    const done = (said: string) => (sent: { ok: boolean }) => {
        if (sent.ok) toast.success(said);
    };
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button size="sm" variant="outline" disabled={pending}>
                    {pending ? "Sent…" : "Manage"}
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                <DropdownMenuLabel>
                    <Account name={account} />
                </DropdownMenuLabel>
                {here.isAdmin &&
                    ([ROLE.member, ROLE.moderator, ROLE.admin] as number[])
                        .filter((role) => role !== member.role)
                        .map((role) => (
                            <DropdownMenuItem key={role} onSelect={() => void run(() => plugin.call("set_role", { community, account, role }))}>
                                Make {ROLE_NAME[role]}
                            </DropdownMenuItem>
                        ))}
                {member.role === ROLE.member && (
                    <>
                        {here.isAdmin && <DropdownMenuSeparator />}
                        {[1, 7, 30].map((days) => (
                            <DropdownMenuItem
                                key={days}
                                onSelect={() => void run(() => plugin.call("silence", { community, account, days })).then(done(`Silenced for ${days} days`))}
                            >
                                Silence for {days} {days === 1 ? "day" : "days"}
                            </DropdownMenuItem>
                        ))}
                        <DropdownMenuItem onSelect={() => void run(() => plugin.call("silence", { community, account, days: 0 })).then(done("Silence ended"))}>
                            End a silence
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem
                            className="text-destructive"
                            onSelect={() => void run(() => plugin.call("ban", { community, account })).then(done("Banned"))}
                        >
                            Ban
                        </DropdownMenuItem>
                    </>
                )}
            </DropdownMenuContent>
        </DropdownMenu>
    );
};

/** Inviting an account, making a link, and (staff) lifting a ban. */
const Invitations = ({ here }: { here: Here }) => {
    const { plugin } = useForum();
    const inviting = useCommand();
    const linking = useCommand();
    const unbanning = useCommand();
    const [name, setName] = useState("");
    const [link, setLink] = useState("");
    const community = here.community.id;
    const account = name.trim().replace(/^@/, "");
    const mayInvite = here.canPost && (here.isStaff || here.community.members_invite);
    if (!mayInvite) return null;
    return (
        <div className="mb-3">
            <div className="flex flex-wrap items-center gap-2">
                <Input value={name} className="w-[190px]" onChange={(e) => setName(e.target.value)} {...quietProps(INVITE_WORDS)} />
                <Button
                    variant="outline"
                    disabled={!account || inviting.pending}
                    onClick={() =>
                        void inviting.run(() => plugin.call("invite", { community, account })).then((sent) => {
                            if (!sent.ok) return;
                            toast.success("Invitation sent");
                            setName("");
                        })
                    }
                >
                    <Mail />
                    {inviting.pending ? "Inviting…" : "Invite"}
                </Button>
                <Button
                    variant="outline"
                    disabled={linking.pending}
                    onClick={() =>
                        void linking.run(() => plugin.call("create_invite_link", { community, uses: 25, days: 7 })).then((made) => {
                            // The command's answer IS the link's secret; it is shown once and kept nowhere.
                            if (made.ok) setLink(joinLink(here.base, made.value));
                        })
                    }
                >
                    {linking.pending ? "Making a link…" : "Invite link"}
                </Button>
                {here.isStaff && (
                    <Button
                        variant="outline"
                        disabled={!account || unbanning.pending}
                        onClick={() =>
                            void unbanning.run(() => plugin.call("unban", { community, account })).then((sent) => {
                                if (!sent.ok) return;
                                toast.success("Ban lifted");
                                setName("");
                            })
                        }
                    >
                        Lift a ban
                    </Button>
                )}
            </div>
            {link && (
                <div className="mt-2">
                    <Input readOnly value={link} aria-label="Invite link" className="font-mono text-[12.5px]" onFocus={(e) => e.target.select()} />
                    <Hint>Good for 25 joins and 7 days. Anyone who has it can join: it is shown this once, so copy it now.</Hint>
                </div>
            )}
        </div>
    );
};

export const MembersPage = () => {
    const here = useHere();
    const { plugin, user } = useForum();
    const { community } = here;
    const version = useVersion("changed,membership_changed,settings_changed", community.id);
    const list = useConnection((page) => plugin.call("members", { community: community.id, page }), {
        key: `members:${community.id}:${user}`,
        size: 40,
        version,
    });
    const staff = here.isStaff && here.canPost;
    return (
        <Page>
            <div className="mb-3 flex items-center gap-2.5">
                <h1 className="text-xl font-semibold">Members</h1>
                <Pill className="tabular-nums">{count(community.members)}</Pill>
            </div>
            {community.invite_only && (
                <Hint className="-mt-1 mb-3">Joining is by invitation. {community.members_invite ? "Any member may invite." : "Staff send invitations."}</Hint>
            )}
            <Invitations here={here} />
            <table className="w-full border-collapse" data-testid="members">
                <thead>
                    <tr>
                        <Th>Member</Th>
                        <Th>Role</Th>
                        <Th className="text-center">Topics</Th>
                        <Th className="text-center">Posts</Th>
                        <Th className="hidden text-center md:table-cell">Likes received</Th>
                        <Th className="hidden md:table-cell">Last post</Th>
                        {staff && <Th />}
                    </tr>
                </thead>
                <tbody>
                    {list.nodes.map((m) => {
                        const owner = m.account === community.owner;
                        return (
                            <tr key={m.no} className="hover:[&>td]:bg-muted/45">
                                <Td>
                                    <div className="flex items-center gap-2.5">
                                        <Avatar account={m.account} size={32} />
                                        <Who account={m.account} />
                                    </div>
                                </Td>
                                <Td>
                                    {m.role === ROLE.left ? (
                                        <span className="text-muted-foreground">left</span>
                                    ) : owner || m.role ? (
                                        <Pill tone="staff">
                                            <Shield />
                                            {ROLE_NAME[m.role] ?? "member"}
                                            {owner && " · owner"}
                                        </Pill>
                                    ) : (
                                        <span className="text-muted-foreground">member</span>
                                    )}
                                </Td>
                                <Td className="text-center tabular-nums">{count(m.topics)}</Td>
                                <Td className="text-center tabular-nums">{count(m.posts)}</Td>
                                <Td className="hidden text-center tabular-nums md:table-cell">{count(m.likes_received)}</Td>
                                <Td className="text-muted-foreground hidden md:table-cell">{m.last_post ? ago(m.last_post) : "—"}</Td>
                                {staff && (
                                    <Td className="whitespace-nowrap text-right">
                                        {m.account !== user && !owner && m.role !== ROLE.left && (here.isAdmin || m.role === ROLE.member) && (
                                            <StaffActions member={m} here={here} />
                                        )}
                                    </Td>
                                )}
                            </tr>
                        );
                    })}
                </tbody>
            </table>
            <ListFoot listing={list} empty="No members to show." />
        </Page>
    );
};
