// A person, as the forum shows one: the picture, what Profiles says of the
// account (a display name, drawn as ordinary words) and the account's name
// (always through <Account>), and the card that opens on either.
import { type ReactNode, useState } from "react";

import { Account } from "@/components/account";
import { Pill } from "@/components/bits";
import { useHereMaybe } from "@/hooks/use-community";
import { useForum, usePerson, useRead } from "@/hooks/use-forum";
import { ROLE_NAME, ago, count, identicon } from "@/lib/format";

import { cn } from "@shared/lib/utils";
import { Popover, PopoverContent, PopoverTrigger } from "@shared/shadcn/ui/popover";

/** When this page loaded: see the picture's address, below. */
const LOADED = Date.now().toString(36);

const Picture = ({ account, size }: { account: string; size: number }) => {
    const person = usePerson(account);
    const [broken, setBroken] = useState(false);
    if (person?.avatar && !broken)
        return (
            <img
                // The plugin gives the picture's path on the Profiles app's site. It is asked for THROUGH THIS PAGE'S OWN
                // HOST (`/proxy/profiles/avatar/<account>`): the node refuses a page that asks another app's host
                // (gofractally/psibase#2328), with a 403 the browser then blocks, and every picture fell back to
                // the identicon (seen 2026-12-10: net::ERR_BLOCKED_BY_ORB for profiles.<root>/avatar/<account>).
                //
                // `?v=<when this page loaded>`: UNTIL THE NODE'S PROXY PASSES 304 THROUGH (HttpServer.cpp
                // `filterProxiedReply` answered 502 for it; mended in source, not yet in a node). The picture is
                // served with an ETag and `no-cache`, so a browser that has it asks again with If-None-Match, the
                // service answers 304, and the proxy made that a 502: the picture showed once and never again.
                // An address the browser has no copy of is asked for plainly. Take the query off with the node's fix.
                src={person.avatar.startsWith("/") ? `/proxy/profiles${person.avatar}?v=${LOADED}` : person.avatar}
                alt=""
                width={size}
                height={size}
                referrerPolicy="no-referrer"
                onError={() => setBroken(true)}
                className="block shrink-0 rounded-full border object-cover"
                style={{ width: size, height: size }}
            />
        );
    const { hue, cells } = identicon(account);
    return (
        <svg width={size} height={size} viewBox="0 0 7 7" aria-hidden className="block shrink-0 rounded-full border">
            <rect width="7" height="7" fill="#27272a" />
            <g fill={`hsl(${hue} 65% 62%)`}>
                {cells.map(([x, y]) => (
                    <rect key={`${x}.${y}`} x={x} y={y} width="1" height="1" />
                ))}
            </g>
        </svg>
    );
};

const CardBody = ({ account }: { account: string }) => {
    const { plugin } = useForum();
    const here = useHereMaybe();
    const person = usePerson(account);
    const community = here?.view.readable ? here.community.id : undefined;
    const { value: member } = useRead(
        community === undefined ? null : () => plugin.call("member", { community, account }),
        `member:${community}:${account}`,
    );
    return (
        <div>
            <div className="flex items-start gap-2.5">
                <Picture account={account} size={56} />
                <div className="min-w-0">
                    {person?.display_name && <div className="text-base font-semibold">{person.display_name}</div>}
                    <Account name={account} />{" "}
                    {member && member.role !== 255 && (
                        <Pill tone={member.role ? "staff" : undefined}>{ROLE_NAME[member.role] ?? "member"}</Pill>
                    )}
                    {member?.role === 255 && <Pill>left</Pill>}
                </div>
            </div>
            <p className="mt-2.5">{person?.bio ? person.bio : <span className="text-muted-foreground">No profile yet.</span>}</p>
            <div className="text-muted-foreground mt-1 text-[11.5px]">Name, picture and bio come from the Profiles app.</div>
            {member && here && (
                <>
                    <hr className="my-2.5" />
                    <div className="text-muted-foreground flex flex-wrap gap-x-4 text-[12.5px]">
                        <span>
                            <b className="text-foreground tabular-nums">{count(member.posts)}</b> posts
                        </span>
                        <span>
                            <b className="text-foreground tabular-nums">{count(member.topics)}</b> topics
                        </span>
                        <span>
                            <b className="text-foreground tabular-nums">{count(member.likes_received)}</b> likes received
                        </span>
                        {member.last_post > 0 && <span>last post {ago(member.last_post)}</span>}
                    </div>
                </>
            )}
        </div>
    );
};

/** What is inside opens the account's card when pressed. */
export const UserCard = ({ account, className, children }: { account: string; className?: string; children: ReactNode }) => {
    const [open, setOpen] = useState(false);
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button type="button" className={cn("cursor-pointer text-left", className)} aria-label={`@${account}: card`}>
                    {children}
                </button>
            </PopoverTrigger>
            {open && (
                <PopoverContent align="start" className="w-80 text-sm">
                    <CardBody account={account} />
                </PopoverContent>
            )}
        </Popover>
    );
};

export const Avatar = ({ account, size = 32, card = true }: { account: string; size?: number; card?: boolean }) =>
    card ? (
        <UserCard account={account} className="shrink-0 rounded-full">
            <Picture account={account} size={size} />
        </UserCard>
    ) : (
        <Picture account={account} size={size} />
    );

/** The display name (if Profiles has one), then the account. */
export const Who = ({ account, card = true }: { account: string; card?: boolean }) => {
    const person = usePerson(account);
    const inner = (
        <>
            {person?.display_name && <b className="font-semibold">{person.display_name}</b>}
            <Account name={account} />
        </>
    );
    return card ? (
        <UserCard account={account} className="inline-flex flex-wrap items-baseline gap-x-1.5">
            {inner}
        </UserCard>
    ) : (
        <span className="inline-flex flex-wrap items-baseline gap-x-1.5">{inner}</span>
    );
};
