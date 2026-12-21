import type { EntryMode } from "@/components/entry-dialog";
import type { Asset } from "@/lib/graphql";

import {
    ChevronRight,
    ExternalLink,
    HandCoins,
    Plus,
    Receipt,
    Search,
    UserPlus,
} from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { ClaimedInviteNicks } from "@/components/claimed-invite-nicks";
import { ActionMenu } from "@/components/currency-card";
import { Money } from "@/components/money";
import { QueryError } from "@/components/query-error";

import { useAvatarTransitionStyle } from "@/hooks/use-avatar-transition";
import {
    profilesContactsGet,
    profilesReadPermission,
    useTallyContacts,
} from "@/hooks/use-tally-contacts";
import { useBookAuths, useInvites } from "@/hooks/use-tally-data";
import {
    type CounterpartyRow,
    accountHref,
    drawableRaw,
} from "@/lib/account-groups";
import { displayAmount, formatMoney, humanToRaw } from "@/lib/amount";
import { inviteClaimedBy } from "@/lib/contacts";

import { Avatar } from "@shared/components/avatar";
import { ShowContactsButton } from "@shared/components/show-contacts-button";
import { useBranding } from "@shared/hooks/use-branding";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

const views = [
    { id: "balances", label: "Balances" },
    { id: "all", label: "All people" },
    { id: "credit", label: "Credit" },
] as const;
export type PeopleView = (typeof views)[number]["id"];

export function PeopleList({
    asset,
    rows,
    view,
    onView,
    onAdd,
    onSend,
    onShare,
}: {
    asset: Asset;
    rows: CounterpartyRow[];
    view: PeopleView;
    onView: (view: PeopleView) => void;
    onAdd: (mode: EntryMode) => void;
    onSend: (account: string) => void;
    onShare: (id: number) => void;
}) {
    const [search, setSearch] = useState("");
    const query = search.trim().toLowerCase();
    const { user, label, contacts, isError, retry, isLoading } =
        useTallyContacts("/accounts?view=all");
    const auths = useBookAuths();
    const invites = useInvites();
    const pending =
        invites.data?.filter(
            (i) => !inviteClaimedBy(i) && i.assetId === asset.id,
        ) ?? [];
    const byAccount = new Map(
        rows
            .filter((r) => r.assetId === asset.id)
            .map((r) => [r.counterparty, r]),
    );
    const emails = new Map(contacts.map((c) => [c.account, c.email]));
    const people = new Set<string>();
    for (const row of rows) {
        if (
            view === "all" ||
            (row.assetId === asset.id &&
                (view === "balances"
                    ? row.hasBalance
                    : row.lineFromThem || row.lineToThem))
        )
            people.add(row.counterparty);
    }
    if (view === "all") {
        for (const contact of contacts) people.add(contact.account);
    }
    // An expense permission can outlive a balance or a credit line.
    const allowances = new Map<string, { yours?: string; theirs?: string }>();
    if (view !== "balances") {
        for (const permission of auths.data ?? []) {
            if (view === "credit" && permission.assetId !== asset.id) continue;
            if (
                permission.expiresAt &&
                permission.expiresAt * 1000 < Date.now()
            )
                continue;
            const yours = permission.creditor === user;
            const name = yours ? permission.debtor : permission.creditor;
            people.add(name);
            if (view === "credit") {
                const allowance = allowances.get(name) ?? {};
                allowance[yours ? "yours" : "theirs"] = formatMoney(
                    humanToRaw(permission.remaining, asset.precision),
                    asset.precision,
                    asset.symbol,
                );
                allowances.set(name, allowance);
            }
        }
    }
    if (user) people.delete(user);
    const names = [...people]
        .filter(
            (name) =>
                !query ||
                [name, label(name), emails.get(name)].some((s) =>
                    s?.toLowerCase().includes(query),
                ),
        )
        .sort((a, b) => label(a).localeCompare(label(b)));
    const withoutBalance = [...byAccount.values()].filter(
        (r) => !r.hasBalance,
    ).length;
    const loading =
        (view === "all" && isLoading) ||
        (view !== "balances" && auths.isPending);
    const incomplete =
        (view === "all" && isError) || (view !== "balances" && auths.isError);

    return (
        <section className="space-y-3">
            <div className="flex items-center justify-between gap-3">
                <h2 className="text-lg font-semibold tracking-tight">People</h2>
                <ActionMenu
                    label="Add"
                    icon={Plus}
                    groups={[
                        {
                            title: "What would you like to do?",
                            items: [
                                {
                                    key: "record",
                                    label: "Record an expense",
                                    description:
                                        "Someone paid you or covered a cost for you outside Tally.",
                                    icon: Receipt,
                                    onClick: () => onAdd("record"),
                                },
                                {
                                    key: "credit",
                                    label: "Offer credit",
                                    description:
                                        "Set how much someone can owe you.",
                                    icon: HandCoins,
                                    onClick: () => onAdd("credit"),
                                },
                                {
                                    key: "invite",
                                    label: "Invite someone",
                                    description:
                                        "Create a private link for someone new.",
                                    icon: UserPlus,
                                    onClick: () => onAdd("invite"),
                                },
                            ],
                        },
                    ]}
                />
            </div>
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div
                    role="group"
                    aria-label="Show people"
                    className="bg-muted grid grid-cols-3 rounded-lg p-1 sm:min-w-72"
                >
                    {views.map(({ id, label }) => (
                        <button
                            type="button"
                            key={id}
                            aria-pressed={view === id}
                            className={cn(
                                "min-h-9 rounded-md px-2 text-sm font-medium sm:min-h-8",
                                view === id
                                    ? "bg-background shadow-sm"
                                    : "text-muted-foreground hover:text-foreground",
                            )}
                            onClick={() => onView(id)}
                        >
                            {label}
                        </button>
                    ))}
                </div>
                {(people.size > 0 || view === "all" || search) && (
                    <div className="relative sm:max-w-64">
                        <Search className="text-muted-foreground pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2" />
                        <Input
                            type="search"
                            value={search}
                            onChange={(e) => setSearch(e.target.value)}
                            aria-label="Search people"
                            placeholder="Search people…"
                            className="pl-9"
                        />
                    </div>
                )}
            </div>
            {view === "all" && <ContactsTools />}
            {view === "all" && isError && (
                <QueryError what="your contacts" onRetry={retry} />
            )}
            {view !== "balances" && auths.isError && (
                <QueryError
                    what="your expense permissions"
                    onRetry={() => void auths.refetch()}
                />
            )}
            {loading ? (
                <p role="status" className="text-muted-foreground text-sm">
                    Loading people…
                </p>
            ) : names.length ? (
                <ul className="divide-y rounded-xl border">
                    {names.map((name) => (
                        <Person
                            key={name}
                            name={name}
                            title={label(name)}
                            row={byAccount.get(name)}
                            allowance={allowances.get(name)}
                            asset={asset}
                            view={view}
                            onSend={() => onSend(name)}
                        />
                    ))}
                </ul>
            ) : incomplete ? null : (
                <div className="space-y-2 rounded-xl border border-dashed px-5 py-7 text-center text-sm">
                    {query ? (
                        <p>
                            No matches. Try another name or a different filter.
                        </p>
                    ) : view === "balances" ? (
                        <>
                            <p className="font-medium">
                                No open {asset.symbol} balances
                            </p>
                            <p className="text-muted-foreground">
                                Did a friend cover lunch? Record your share. No
                                credit line needed.
                            </p>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => onAdd("record")}
                            >
                                Record an expense
                            </Button>
                        </>
                    ) : view === "credit" ? (
                        <>
                            <p>
                                Credit limits let someone owe you up to a set
                                amount.
                            </p>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => onAdd("credit")}
                            >
                                Offer credit
                            </Button>
                        </>
                    ) : (
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => onAdd("invite")}
                        >
                            Invite someone
                        </Button>
                    )}
                </div>
            )}
            {view === "balances" && withoutBalance > 0 && !query && (
                <Button
                    variant="link"
                    className="h-auto px-0 text-sm"
                    onClick={() => onView("credit")}
                >
                    View credit · {withoutBalance} with no balance
                </Button>
            )}
            {!query && (
                <>
                    {invites.isError && (
                        <QueryError
                            what="invitations"
                            onRetry={() => void invites.refetch()}
                        />
                    )}
                    {pending.map((invite) => {
                        const expired =
                            invite.expiry > 0 &&
                            invite.expiry * 1000 < Date.now();
                        return (
                            <button
                                key={invite.id}
                                type="button"
                                className="hover:bg-muted/40 flex w-full items-center gap-3 rounded-xl border p-4 text-left text-sm"
                                onClick={() => onShare(invite.id)}
                            >
                                <UserPlus className="size-5" />
                                <span className="flex-1">
                                    <span className="block font-medium">
                                        {expired
                                            ? "Expired invite"
                                            : "Pending invite"}
                                    </span>
                                    <span className="text-muted-foreground">
                                        {humanToRaw(
                                            invite.deposit,
                                            asset.precision,
                                        ) > 0n &&
                                            `You’ll owe ${displayAmount(invite.deposit)} ${asset.symbol} when claimed. `}
                                        {humanToRaw(
                                            invite.limit,
                                            asset.precision,
                                        ) > 0n &&
                                            `Credit offered: ${displayAmount(invite.limit)} ${asset.symbol}`}
                                    </span>
                                </span>
                                <ChevronRight className="size-4" />
                            </button>
                        );
                    })}
                    <ClaimedInviteNicks returnPath="/accounts" compact />
                </>
            )}
        </section>
    );
}

function ContactsTools() {
    const { data: network } = useBranding();
    return (
        <div className="flex flex-wrap items-center gap-2">
            <ShowContactsButton
                returnPath="/accounts?view=all"
                canReadContacts={profilesReadPermission}
                getContacts={profilesContactsGet}
            />
            <Button asChild size="sm" variant="ghost">
                <a
                    href={siblingUrl(null, network, "contacts")}
                    target="_blank"
                    rel="noreferrer"
                >
                    Manage contacts <ExternalLink />
                </a>
            </Button>
        </div>
    );
}

function Person({
    name,
    title,
    asset,
    row,
    allowance,
    view,
    onSend,
}: {
    name: string;
    title: string;
    asset: Asset;
    row?: CounterpartyRow;
    allowance?: { yours?: string; theirs?: string };
    view: PeopleView;
    onSend: () => void;
}) {
    const avatarTransition = useAvatarTransitionStyle(name);
    const { symbol, precision } = asset;
    const available =
        row && drawableRaw(row.lineFromThem, row.youOwe, precision);
    const offered = row?.lineToThem;
    const net = row?.net ?? 0n;
    return (
        <li className="hover:bg-muted/40 flex items-center gap-2 px-3 sm:px-4">
            <Link
                className="flex min-w-0 flex-1 items-center gap-3 py-3 sm:py-4"
                to={`${accountHref(name)}?asset=${asset.id}${view === "balances" ? "" : `&view=${view}`}`}
                viewTransition
            >
                <Avatar
                    account={name}
                    className="size-10 shrink-0"
                    style={avatarTransition}
                />
                <div className="min-w-0 flex-1">
                    <p className="truncate font-semibold">{title}</p>
                    {title !== name && (
                        <p className="text-muted-foreground truncate text-xs">
                            @{name}
                        </p>
                    )}
                    {view === "credit" && (
                        <div className="text-muted-foreground mt-1 text-xs [overflow-wrap:anywhere] sm:text-sm">
                            {available !== undefined && (
                                <p>
                                    Available credit:{" "}
                                    {formatMoney(available, precision, symbol)}
                                </p>
                            )}
                            {offered && (
                                <p>
                                    Their credit limit:{" "}
                                    {formatMoney(
                                        humanToRaw(offered.limit, precision),
                                        precision,
                                        symbol,
                                    )}
                                </p>
                            )}
                            {allowance?.theirs && (
                                <p>
                                    They can record expenses: {allowance.theirs}
                                </p>
                            )}
                            {allowance?.yours && (
                                <p>
                                    You can record expenses: {allowance.yours}
                                </p>
                            )}
                        </div>
                    )}
                </div>
                {net !== 0n && (
                    <div className="max-w-[44%] text-right">
                        <p className="text-muted-foreground text-xs">
                            {net > 0n ? "Owes you" : "You owe"}
                        </p>
                        <p
                            className={cn(
                                "font-semibold tracking-tight sm:text-lg",
                                net > 0n
                                    ? "text-emerald-800 dark:text-emerald-300"
                                    : "text-amber-900 dark:text-amber-300",
                            )}
                        >
                            <Money
                                raw={net > 0n ? net : -net}
                                precision={precision}
                                symbol={symbol}
                            />
                        </p>
                    </div>
                )}
                {view !== "all" && (
                    <ChevronRight className="text-muted-foreground size-4 shrink-0" />
                )}
            </Link>
            {view === "all" && (
                <Button
                    variant="outline"
                    size="sm"
                    className="min-h-10 sm:min-h-8"
                    aria-label={`Send to ${title}`}
                    onClick={onSend}
                >
                    Send
                </Button>
            )}
        </li>
    );
}
