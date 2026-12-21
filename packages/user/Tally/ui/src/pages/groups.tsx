import { ArrowLeft, ChevronRight, Plus, X } from "lucide-react";
import { useState } from "react";
import { Link, useParams } from "react-router-dom";

import { AccountSuggestions } from "@/components/account-suggestions";
import { GroupExpenseForm } from "@/components/group-expense-form";
import {
    GroupInvites,
    InviteCost,
    MemberField,
    type MemberInput,
    PrivateLink,
    memberError,
} from "@/components/group-invites";
import { PageHeader } from "@/components/page-header";
import { QueryError } from "@/components/query-error";

import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import {
    type ExpenseGroup,
    pendingMembers,
    useExpenseGroup,
    useExpenseGroups,
    useGroupAction,
    useGroupInviteCost,
} from "@/hooks/use-expense-groups";
import { formatRawAmount } from "@/lib/amount";
import { groupBalances, groupInvoiceNotice } from "@/lib/group-balances";
import { invoicePayPath } from "@/lib/invoice-url";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { toast } from "@shared/shadcn/ui/sonner";

const panel =
    "bg-card min-w-0 space-y-4 rounded-xl border p-4 sm:p-5 [overflow-wrap:anywhere]";
const muted = "text-muted-foreground text-sm";
const changeNotice =
    "Changing expenses cancels outstanding group invoices. Payments already made still count.";

export function GroupsPage() {
    const { data: user } = useCurrentUser();
    const { id } = useParams();
    if (!user) return null;
    if (!id) return <GroupList key={user} user={user} />;
    return (
        <div className="mx-auto max-w-3xl space-y-5">
            <Link
                className="inline-flex items-center gap-2 text-sm"
                to="/groups"
            >
                <ArrowLeft className="size-4" /> All groups
            </Link>
            {/^[1-9]\d{0,9}$/.test(id) && Number(id) <= 0xffffffff ? (
                <GroupDetail
                    user={user}
                    id={Number(id)}
                    key={`${user}:${id}`}
                />
            ) : (
                <p role="alert">Invalid group link.</p>
            )}
        </div>
    );
}

function CreateGroup({ user, close }: { user: string; close: () => void }) {
    const [name, setName] = useState("");
    const [others, setOthers] = useState<MemberInput[]>([
        { invite: false, value: "" },
    ]);
    const { run, busy, created } = useGroupAction(user);
    const [done, setDone] = useState(false);
    const members = [
        user,
        ...others.filter((m) => !m.invite).map((m) => m.value.trim()),
    ];
    const labels = others.filter((m) => m.invite).map((m) => m.value.trim());
    const cost = useGroupInviteCost(labels.length > 0 && !done);
    const tooLong = new TextEncoder().encode(name.trim()).length > 80;
    const error = memberError(members, labels);
    const valid =
        name.trim() &&
        !tooLong &&
        !error &&
        others.every((m) => m.value.trim()) &&
        (!labels.length || cost.isSuccess);
    if (done)
        return (
            <section className={panel}>
                <h2 className="font-semibold">{name.trim()} · Group created</h2>
                <p className={muted}>
                    Send each single-use link privately to the person named.
                    Open the group to check expiry or replace a link.
                </p>
                {created.map((link, i) => (
                    <div
                        key={link.inviteId}
                        className="flex items-center justify-between gap-2 border-t pt-3"
                    >
                        <span className="min-w-0 font-medium">{labels[i]}</span>
                        <PrivateLink
                            label={labels[i]}
                            token={link.inviteToken}
                        />
                    </div>
                ))}
                <Button onClick={close}>Done</Button>
            </section>
        );
    return (
        <form
            className={panel}
            onSubmit={async (e) => {
                e.preventDefault();
                if (!valid || busy) return;
                if (labels.length) {
                    if (
                        await run(
                            "createInvitedGroup",
                            name.trim(),
                            members,
                            labels,
                        )
                    )
                        setDone(true);
                } else if (await run("createGroup", name.trim(), members)) {
                    toast.success("Group created");
                    close();
                }
            }}
        >
            <fieldset disabled={busy} className="grid min-w-0 gap-4">
                <legend className="mb-3 font-semibold">New group</legend>
                <label className="grid gap-2 text-sm">
                    Group name
                    <Input
                        required
                        placeholder="Queenstown trip"
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                    />
                </label>
                {tooLong && (
                    <p role="alert">Use at most 80 bytes for the name.</p>
                )}
                <div className="space-y-2">
                    <p className="text-sm font-medium">
                        Members · {user} (you)
                    </p>
                    <AccountSuggestions id="group-contacts" />
                    {others.map((other, i) => (
                        <div key={i} className="flex gap-2">
                            <MemberField
                                member={other}
                                index={i + 2}
                                onChange={(next) =>
                                    setOthers(
                                        others.map((m, j) =>
                                            j === i ? next : m,
                                        ),
                                    )
                                }
                            />
                            {others.length > 1 && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    aria-label={`Remove member ${i + 2}`}
                                    onClick={() =>
                                        setOthers(
                                            others.filter((_, j) => j !== i),
                                        )
                                    }
                                >
                                    <X />
                                </Button>
                            )}
                        </div>
                    ))}
                    {error && (
                        <p role="alert" className="text-destructive text-sm">
                            {error}
                        </p>
                    )}
                    {others.length < 15 && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() =>
                                setOthers([
                                    ...others,
                                    { invite: false, value: "" },
                                ])
                            }
                        >
                            <Plus /> Add member
                        </Button>
                    )}
                </div>
                <p className={muted}>
                    Members can see and add expenses. Check account names before
                    adding them. Choose a personal invite to split expenses with
                    someone before they join.
                </p>
                {labels.length > 0 && (
                    <InviteCost cost={cost} count={labels.length} />
                )}
                <div className="flex justify-end gap-2">
                    <Button type="button" variant="ghost" onClick={close}>
                        Cancel
                    </Button>
                    <Button disabled={!valid}>Create group</Button>
                </div>
            </fieldset>
        </form>
    );
}

function GroupList({ user }: { user: string }) {
    const query = useExpenseGroups(user);
    const [creating, setCreating] = useState(false);
    const groups = query.data?.pages.flat() ?? [];
    return (
        <div className="mx-auto max-w-3xl space-y-4">
            <PageHeader
                title="Group expenses"
                description="Split shared costs and settle just the difference."
                action={
                    !creating && (
                        <Button onClick={() => setCreating(true)}>
                            <Plus /> New group
                        </Button>
                    )
                }
            />
            {creating && (
                <CreateGroup user={user} close={() => setCreating(false)} />
            )}
            {query.isPending ? (
                <p role="status">Loading groups…</p>
            ) : query.isError ? (
                <QueryError
                    what="groups"
                    onRetry={() => void query.refetch()}
                />
            ) : !groups.length && !creating ? (
                <section className={panel}>
                    <h2 className="font-semibold">
                        Sharing a trip, dinner or household?
                    </h2>
                    <p className={muted}>
                        Create a group, add what each person paid, then review
                        the live balances. Settle up whenever you like and keep
                        adding expenses.
                    </p>
                </section>
            ) : (
                groups.map((g) => (
                    <Link
                        key={g.id}
                        to={`/groups/${g.id}`}
                        className="bg-card hover:bg-muted/50 flex items-center gap-3 rounded-xl border p-4"
                    >
                        <div className="min-w-0 flex-1 space-y-1 break-words">
                            <h2 className="font-semibold">{g.name}</h2>
                            <p className={muted}>
                                By {g.owner} · {g.members.length} members ·{" "}
                                {g.expenseCount}{" "}
                                {g.expenseCount === 1 ? "expense" : "expenses"}
                            </p>
                            <p className="text-sm font-medium">
                                {g.cancelled
                                    ? "Cancelled"
                                    : g.finalized
                                      ? "Finalized"
                                      : "Active"}
                            </p>
                        </div>
                        <ChevronRight className="size-4" />
                    </Link>
                ))
            )}
            {query.hasNextPage && (
                <Button
                    variant="outline"
                    disabled={query.isFetching}
                    onClick={() => void query.fetchNextPage()}
                >
                    Older groups
                </Button>
            )}
        </div>
    );
}

type Format = (amount: bigint | string, assetId: number) => string;

function Totals({
    group,
    format,
    user,
}: {
    group: ExpenseGroup;
    format: Format;
    user: string;
}) {
    return groupBalances(group).map(
        ({ asset, rows, total, settled, transfers }) => {
            return (
                <section className={panel} key={asset}>
                    <h2 className="font-semibold tabular-nums">
                        Total spent · {format(total, asset)}
                    </h2>
                    {transfers.length > 0 && (
                        <div className="space-y-1 text-sm tabular-nums">
                            <h3 className="font-medium">
                                Settlements · {format(settled, asset)}
                            </h3>
                            {transfers.map((s, i) => (
                                <p key={i}>
                                    {s.debtor} → {s.creditor} ·{" "}
                                    {format(s.amount, asset)}
                                </p>
                            ))}
                        </div>
                    )}
                    <div className="overflow-x-auto">
                        <table className="w-full whitespace-nowrap text-right text-sm tabular-nums">
                            <thead className={muted}>
                                <tr>
                                    <th className="py-2 text-left">Member</th>
                                    <th className="px-3">Paid</th>
                                    <th className="px-3">Share</th>
                                    <th>Net</th>
                                </tr>
                            </thead>
                            <tbody>
                                {rows.map(({ member: m, paid, share, net }) => {
                                    return (
                                        <tr key={m} className="border-t">
                                            <th className="py-3 text-left font-medium">
                                                {m}
                                                {m === user ? " (you)" : ""}
                                            </th>
                                            <td className="px-3">
                                                {format(paid, asset)}
                                            </td>
                                            <td className="px-3">
                                                {format(share, asset)}
                                            </td>
                                            <td className="font-medium">
                                                {net === 0n
                                                    ? "Even"
                                                    : net > 0n
                                                      ? `Gets ${format(net, asset)}`
                                                      : `Owes ${format(-net, asset)}`}
                                            </td>
                                        </tr>
                                    );
                                })}
                            </tbody>
                        </table>
                    </div>
                </section>
            );
        },
    );
}

function revealEditor(node: HTMLElement | null) {
    node?.scrollIntoView({ block: "nearest" });
}

function GroupDetail({ user, id }: { user: string; id: number }) {
    const query = useExpenseGroup(user, id);
    const assets = useAssetMap();
    const actions = useGroupAction(user);
    const { run, busy } = actions;
    const [draft, setDraft] = useState<{
        revision: number;
        index?: number;
    } | null>(null);
    const { confirm, confirmDialog } = useConfirm();
    if (query.isError)
        return (
            <QueryError
                what="this group"
                onRetry={() => void query.refetch()}
            />
        );
    if (assets.isError)
        return (
            <QueryError
                what="currencies"
                onRetry={() => void assets.refetch()}
            />
        );
    if (query.isPending || assets.isPending)
        return <p role="status">Loading expenses…</p>;
    const g = query.data;
    if (!g)
        return (
            <p role="status">Group unavailable. Check your account or link.</p>
        );
    if (
        [g.expenses, g.settlements, g.payments].some((items) =>
            items.some((item) => !assets.byId.has(item.assetId)),
        )
    )
        return (
            <QueryError
                what="group currencies"
                onRetry={() => void assets.refetch()}
            />
        );
    const format: Format = (amount, asset) =>
        `${formatRawAmount(String(amount), assets.precisionOf(asset))} ${assets.symbolOf(asset)}`;
    const active = !g.cancelled && !g.finalized;
    const revision = g.revision;
    const pending = pendingMembers(g);
    return (
        <>
            <PageHeader
                title={g.name}
                description={`Group #${id} · Created by ${g.owner}`}
                action={
                    active &&
                    !draft && (
                        <Button
                            disabled={busy}
                            onClick={() => setDraft({ revision })}
                        >
                            <Plus /> Add expense
                        </Button>
                    )
                }
            />
            {active && draft && (
                <section className={panel} ref={revealEditor}>
                    <h2 className="font-semibold">
                        {draft.index === undefined
                            ? "Add expense"
                            : "Edit expense"}
                    </h2>
                    {draft.revision !== revision ? (
                        <div role="alert">
                            This group changed. Review the latest balances and
                            reopen the expense form.{" "}
                            <Button
                                variant="outline"
                                onClick={() => setDraft(null)}
                            >
                                Dismiss
                            </Button>
                        </div>
                    ) : (
                        <>
                            <p className={muted}>
                                {changeNotice} Use up to four currencies per
                                group.
                            </p>
                            <GroupExpenseForm
                                user={user}
                                group={g}
                                busy={busy}
                                expense={
                                    draft.index === undefined
                                        ? undefined
                                        : g.expenses[draft.index]
                                }
                                onCancel={() => setDraft(null)}
                                onSave={async (payer, memo, asset, shares) => {
                                    const ok =
                                        draft.index === undefined
                                            ? await run(
                                                  "addExpense",
                                                  id,
                                                  draft.revision,
                                                  payer,
                                                  memo,
                                                  asset,
                                                  shares,
                                              )
                                            : await run(
                                                  "editExpense",
                                                  id,
                                                  draft.revision,
                                                  draft.index,
                                                  payer,
                                                  memo,
                                                  asset,
                                                  shares,
                                              );
                                    if (ok) setDraft(null);
                                    return ok;
                                }}
                            />
                        </>
                    )}
                </section>
            )}
            <section className={panel}>
                <h2 className="font-semibold">
                    {g.cancelled
                        ? "Cancelled"
                        : g.finalized
                          ? "Finalized · Original balances"
                          : "Members"}
                </h2>
                <ul className="flex flex-wrap gap-2">
                    {g.members.map((m) => (
                        <li
                            key={m}
                            className="bg-muted inline-flex items-center gap-1 rounded-full px-3 py-1 text-sm"
                        >
                            {m}
                            {m === user ? " (you)" : ""}
                        </li>
                    ))}
                </ul>
                {pending.size > 0 && (
                    <p className={muted}>
                        Pending seats can share expenses. They can’t pay or
                        receive invoices until claimed.
                    </p>
                )}
                {g.owner === user && (
                    <GroupInvites
                        group={g}
                        actions={actions}
                        locked={!!draft || query.isFetching}
                    />
                )}
                {!g.expenses.length && active && (
                    <p className={muted}>
                        Any member can add an expense. Record who paid and how
                        much each person should cover.
                    </p>
                )}
            </section>
            <Totals group={g} user={user} format={format} />
            {!!g.expenses.length && (
                <section className={panel}>
                    <h2 className="font-semibold">
                        Expenses · {g.expenses.length}
                    </h2>
                    {g.expenses.map((e, i) => (
                        <details
                            key={`${revision}:${i}`}
                            className="border-t pt-3 text-sm"
                        >
                            <summary className="cursor-pointer">
                                <span className="font-medium">{e.memo}</span> ·{" "}
                                {e.payer} paid{" "}
                                {format(
                                    e.shares.reduce(
                                        (n, s) => n + BigInt(s),
                                        0n,
                                    ),
                                    e.assetId,
                                )}
                            </summary>
                            <div className="mt-3 space-y-2 pl-4">
                                <p className={muted}>Added by {e.author}</p>
                                {e.shares.map((s, j) => (
                                    <div
                                        key={j}
                                        className="flex justify-between gap-2"
                                    >
                                        <span>{g.members[j]}</span>
                                        <span className="tabular-nums">
                                            {format(s, e.assetId)}
                                        </span>
                                    </div>
                                ))}
                                {active &&
                                    !draft &&
                                    (g.owner === user || e.author === user) && (
                                        <div className="flex flex-wrap gap-2">
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() =>
                                                    setDraft({
                                                        revision,
                                                        index: i,
                                                    })
                                                }
                                            >
                                                Edit
                                            </Button>
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                disabled={busy}
                                                onClick={async () => {
                                                    if (
                                                        await confirm({
                                                            title: "Remove expense?",
                                                            description:
                                                                changeNotice,
                                                            confirmLabel:
                                                                "Remove",
                                                            destructive: true,
                                                        })
                                                    )
                                                        await run(
                                                            "removeExpense",
                                                            id,
                                                            revision,
                                                            i,
                                                        );
                                                }}
                                            >
                                                Remove expense
                                            </Button>
                                        </div>
                                    )}
                            </div>
                        </details>
                    ))}
                </section>
            )}
            {!g.cancelled &&
                (g.expenses.length > 0 ||
                    g.settlements.length > 0 ||
                    g.payments.length > 0) && (
                    <section className={panel}>
                        <h2 className="font-semibold">
                            {g.finalized
                                ? "Final settlement plan"
                                : "Outstanding balances"}
                        </h2>
                        <p className={muted}>
                            {g.finalized
                                ? "This legacy plan does not track payments. Open invoices can still be paid separately."
                                : "Either party can create an invoice for the outstanding amount. Creating an invoice does not move money."}
                        </p>
                        {!g.finalized && (
                            <p className={muted}>{groupInvoiceNotice}</p>
                        )}
                        {!g.payments.length && (
                            <p>Everyone is even. No invoices needed.</p>
                        )}
                        {g.payments.map((p, i) => (
                            <div
                                key={i}
                                className="flex flex-wrap items-center justify-between gap-3 border-t pt-3 text-sm"
                            >
                                <div>
                                    <p>
                                        {p.debtor} → {p.creditor}
                                    </p>
                                    <p className="font-semibold tabular-nums">
                                        {format(p.amount, p.assetId)}
                                    </p>
                                </div>
                                {pending.has(p.debtor) ||
                                pending.has(p.creditor) ? (
                                    <span className={muted}>
                                        Waiting for invite claim
                                    </span>
                                ) : (
                                    (p.debtor === user ||
                                        p.creditor === user) &&
                                    (p.invoiceId && p.remaining !== null ? (
                                        <Button variant="outline" asChild>
                                            <Link
                                                to={invoicePayPath(p.invoiceId)}
                                            >
                                                {p.debtor === user
                                                    ? "Pay"
                                                    : "View invoice"}{" "}
                                                ·{" "}
                                                {format(p.remaining, p.assetId)}
                                            </Link>
                                        </Button>
                                    ) : active ? (
                                        <Button
                                            disabled={
                                                busy ||
                                                !!draft ||
                                                query.isFetching
                                            }
                                            onClick={() =>
                                                void run(
                                                    "settleGroup",
                                                    id,
                                                    revision,
                                                    i,
                                                )
                                            }
                                        >
                                            Create invoice
                                        </Button>
                                    ) : p.invoiceId ? (
                                        <span className={muted}>Closed</span>
                                    ) : null)
                                )}
                            </div>
                        ))}
                    </section>
                )}
            {active &&
                !g.expenses.length &&
                !g.settlements.length &&
                !draft &&
                g.owner === user && (
                    <Button
                        variant="ghost"
                        disabled={busy}
                        onClick={async () => {
                            if (
                                await confirm({
                                    title: "Cancel this group?",
                                    description:
                                        "This empty group will close and can no longer accept expenses.",
                                    destructive: true,
                                    confirmLabel: "Cancel group",
                                    cancelLabel: "Keep group",
                                })
                            )
                                await run("cancelGroup", id, revision);
                        }}
                    >
                        Cancel group
                    </Button>
                )}
            {confirmDialog}
        </>
    );
}
