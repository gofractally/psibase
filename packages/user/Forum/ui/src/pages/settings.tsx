// Settings (admins): the fields of "Start a community", the categories,
// the staff, and handing the community on.
import { Plus } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { Account } from "@/components/account";
import { CategoryTag, FieldLabel, Hint, Page, Pill } from "@/components/bits";
import { AccessFields, HuePicker, MetaFields, type Policy } from "@/components/community-form";
import { type Here, useHere } from "@/hooks/use-community";
import { useCommand, useForum } from "@/hooks/use-forum";
import { NEW_OWNER_WORDS, quietProps } from "@/lib/quiet";
import type { Category, Community, Meta } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { toast } from "@shared/shadcn/ui/sonner";

const MAX_CATEGORIES = 32;

const metaOf = (c: Community): Meta => ({ name: c.name, glyph: c.glyph, hue: c.hue, description: c.description });
const policyOf = (c: Community): Policy => ({ members_only: c.members_only, invite_only: c.invite_only, members_invite: c.members_invite });
const same = (a: object, b: object) => JSON.stringify(a) === JSON.stringify(b);

const CategoryForm = ({ category, here, close }: { category: Category; here: Here; close: () => void }) => {
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const [c, setC] = useState(category);
    const exists = here.categories.some((x) => x.id === category.id);
    const community = here.community.id;
    return (
        <div className="bg-muted/40 my-2 rounded-[10px] border p-3">
            <div className="flex flex-wrap items-center gap-2">
                <Input value={c.name} placeholder="Announcements" aria-label="Category" maxLength={32} autoComplete="off" className="w-[200px]" onChange={(e) => setC({ ...c, name: e.target.value })} />
                <Input
                    value={c.description}
                    placeholder="What belongs here"
                    aria-label="Category description"
                    maxLength={120}
                    className="min-w-[200px] flex-1"
                    onChange={(e) => setC({ ...c, description: e.target.value })}
                />
            </div>
            <div className="mt-2 flex flex-wrap items-center gap-2">
                <HuePicker hue={c.hue} onChange={(hue) => setC({ ...c, hue })} />
                <label className="ml-2 flex items-center gap-2">
                    <input type="checkbox" checked={c.staff_only} onChange={(e) => setC({ ...c, staff_only: e.target.checked })} />
                    Only staff start topics
                </label>
                <span className="flex-1" />
                {exists && (
                    <Button
                        size="sm"
                        variant="destructive"
                        disabled={pending}
                        onClick={() =>
                            void run(() => plugin.call("remove_category", { community, category: c.id })).then((sent) => {
                                if (sent.ok) close();
                            })
                        }
                    >
                        Remove
                    </Button>
                )}
                <Button size="sm" variant="outline" onClick={close}>
                    Cancel
                </Button>
                <Button
                    size="sm"
                    disabled={pending || !c.name.trim()}
                    onClick={() =>
                        void run(() =>
                            plugin.call("set_category", {
                                community,
                                category: c.id,
                                name: c.name.trim(),
                                description: c.description,
                                hue: c.hue,
                                staff_only: c.staff_only,
                            }),
                        ).then((sent) => {
                            if (sent.ok) close();
                        })
                    }
                >
                    {pending ? "Saving…" : exists ? "Save category" : "Add category"}
                </Button>
            </div>
        </div>
    );
};

const Transfer = ({ here }: { here: Here }) => {
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const [open, setOpen] = useState(false);
    const [name, setName] = useState("");
    const to = name.trim().replace(/^@/, "");
    if (!open)
        return (
            <Button variant="destructive" onClick={() => setOpen(true)}>
                Transfer ownership…
            </Button>
        );
    return (
        <div className="border-destructive/40 mt-3 w-full rounded-[10px] border p-3">
            <p>
                The new owner becomes the admin who cannot be removed. You stay an admin, and the new owner can remove you. The account must
                be a member.
            </p>
            <div className="mt-2 flex flex-wrap items-center gap-2">
                <Input value={name} className="w-[200px]" onChange={(e) => setName(e.target.value)} {...quietProps(NEW_OWNER_WORDS)} />
                <Button variant="outline" onClick={() => setOpen(false)}>
                    Cancel
                </Button>
                <Button
                    variant="destructive"
                    disabled={!to || pending}
                    onClick={() =>
                        void run(() => plugin.call("transfer_ownership", { community: here.community.id, to })).then((sent) => {
                            if (sent.ok) setOpen(false);
                        })
                    }
                >
                    {pending ? (
                        "Handing over…"
                    ) : (
                        <>
                            Hand {here.community.name} to {to ? <Account name={to} className="text-inherit" /> : "…"}
                        </>
                    )}
                </Button>
            </div>
        </div>
    );
};

export const SettingsPage = () => {
    const here = useHere();
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const c = here.community;
    // What the user is changing is theirs; what they have not touched follows the community.
    const [meta, setMeta] = useState<Meta | null>(null);
    const [policy, setPolicy] = useState<Policy | null>(null);
    const [editing, setEditing] = useState<Category | null>(null);
    if (!here.isAdmin) return <Page className="text-muted-foreground">Admins only.</Page>;

    const shownMeta = meta ?? metaOf(c);
    const shownPolicy = policy ?? policyOf(c);
    const metaChanged = !same(shownMeta, metaOf(c));
    const policyChanged = !same(shownPolicy, policyOf(c));
    const save = async () => {
        // One transaction for each thing that changed, and only those.
        if (metaChanged) {
            const sent = await run(() => plugin.call("set_meta", { community: c.id, meta: { ...shownMeta, name: shownMeta.name.trim() } }));
            if (!sent.ok) return;
            setMeta(null);
        }
        if (policyChanged) {
            const sent = await run(() => plugin.call("set_policy", { community: c.id, ...shownPolicy }));
            if (!sent.ok) return;
            setPolicy(null);
        }
        toast.success("Settings saved");
    };
    const free = Array.from({ length: MAX_CATEGORIES }, (_, i) => i + 1).find((id) => !here.categories.some((x) => x.id === id));

    return (
        <Page className="max-w-[680px]">
            <h1 className="text-xl font-semibold">Settings</h1>
            <MetaFields meta={shownMeta} onMeta={setMeta} slug={c.slug} />
            <AccessFields policy={shownPolicy} onPolicy={setPolicy} />
            {policyChanged && c.members_only && !shownPolicy.members_only && (
                <Hint className="text-warn">Making the community public shows everyone everything it holds, from the next block.</Hint>
            )}
            <div className="mt-4 flex items-center gap-2.5">
                <Button size="lg" disabled={pending || !(metaChanged || policyChanged) || !shownMeta.name.trim()} onClick={() => void save()}>
                    {pending ? "Saving, waiting for a block…" : "Save changes"}
                </Button>
                {(metaChanged || policyChanged) && !pending && (
                    <Button
                        size="lg"
                        variant="outline"
                        onClick={() => {
                            setMeta(null);
                            setPolicy(null);
                        }}
                    >
                        Discard
                    </Button>
                )}
            </div>

            <FieldLabel className="mt-7">Categories</FieldLabel>
            <table className="w-full border-collapse text-[13px]" data-testid="categories">
                <tbody>
                    {here.categories.map((g) => (
                        <tr key={g.id}>
                            <td className="border-b px-2.5 py-[7px]">
                                <CategoryTag category={g} className="text-foreground" />
                            </td>
                            <td className="text-muted-foreground border-b px-2.5 py-[7px]">{g.description}</td>
                            <td className="border-b px-2.5 py-[7px]">{g.staff_only && <Pill>staff start topics</Pill>}</td>
                            <td className="border-b px-2.5 py-[7px] text-right">
                                <Button size="sm" variant="outline" onClick={() => setEditing(g)}>
                                    Edit
                                </Button>
                            </td>
                        </tr>
                    ))}
                </tbody>
            </table>
            {editing ? (
                <CategoryForm key={editing.id} category={editing} here={here} close={() => setEditing(null)} />
            ) : free !== undefined ? (
                <Button
                    size="sm"
                    variant="outline"
                    className="mt-2"
                    onClick={() => setEditing({ id: free, name: "", description: "", hue: 210, staff_only: false, topics: 0 })}
                >
                    <Plus />
                    Add category
                </Button>
            ) : (
                <Hint>A community has at most {MAX_CATEGORIES} categories.</Hint>
            )}

            <FieldLabel className="mt-7">Staff</FieldLabel>
            <Hint className="mt-0">
                Appoint moderators and admins on the{" "}
                <Link to={`${here.base}/members`} className="underline">
                    Members
                </Link>{" "}
                page. Moderators can hide posts, close and pin topics, silence and ban.
            </Hint>
            {here.isOwner && (
                <div className="mt-[22px] flex flex-wrap items-center gap-2.5">
                    <span className="text-muted-foreground">You are the owner.</span>
                    <span className="flex-1" />
                    <Transfer here={here} />
                </div>
            )}
        </Page>
    );
};
