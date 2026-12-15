// The fields of a community: what it is called and how it looks, and who
// may see it and join. The same on "Start a community" and on Settings.
import { Globe, Lock, Mail, Users } from "lucide-react";
import { type ReactNode, useId } from "react";

import { FieldLabel, Hint } from "@/components/bits";
import type { Meta } from "@/plugin";
import { cn } from "@shared/lib/utils";
import { Input } from "@shared/shadcn/ui/input";
import { Textarea } from "@shared/shadcn/ui/textarea";

export const HUES = [258, 210, 190, 140, 80, 40, 12, 340, 300];

export type Policy = { members_only: boolean; invite_only: boolean; members_invite: boolean };

/**
 * The colour of the icon: ONE OF A ROW OF COLOUR DOTS, the chosen one ringed. Each is a choice among the others (a
 * radio), not a button: small round dots that read as colours to pick from, and nothing here looks like an action.
 */
export const HuePicker = ({ hue, onChange }: { hue: number; onChange: (hue: number) => void }) => {
    const name = useId();
    return (
        <span role="radiogroup" aria-label="Colour" className="flex flex-wrap items-center gap-1.5" data-testid="hues">
            {HUES.map((h, i) => (
                <label
                    key={h}
                    className={cn("grid size-7 cursor-pointer place-items-center rounded-full border-2 border-transparent", h === hue && "border-foreground")}
                >
                    <input type="radio" name={name} className="sr-only" checked={h === hue} onChange={() => onChange(h)} aria-label={`Colour ${i + 1} of ${HUES.length}`} />
                    <span aria-hidden className="size-[18px] rounded-full" style={{ background: `hsl(${h} 55% 42%)` }} />
                </label>
            ))}
        </span>
    );
};

export const MetaFields = ({
    meta,
    onMeta,
    slug,
    onSlug,
}: {
    meta: Meta;
    onMeta: (meta: Meta) => void;
    slug: string;
    /** Absent: the address is fixed. */
    onSlug?: (slug: string) => void;
}) => (
    <>
        <FieldLabel htmlFor="c-name">Name</FieldLabel>
        <Input id="c-name" value={meta.name} maxLength={48} placeholder="Backyard Growers" onChange={(e) => onMeta({ ...meta, name: e.target.value })} />
        <FieldLabel htmlFor="c-slug">Address</FieldLabel>
        <div className="flex items-center gap-2.5">
            <span className="text-muted-foreground font-mono">{window.location.host}/c/</span>
            <Input
                id="c-slug"
                value={slug}
                maxLength={24}
                disabled={!onSlug}
                placeholder="gardening"
                className="max-w-[220px]"
                onChange={(e) => onSlug?.(e.target.value.toLowerCase())}
            />
        </div>
        <Hint>{onSlug ? "3 to 24 characters: a to z, 0 to 9 and hyphen. It cannot be changed later." : "The address cannot be changed."}</Hint>
        <FieldLabel htmlFor="c-glyph">Icon</FieldLabel>
        <div className="flex flex-wrap items-center gap-2.5">
            <span
                className="grid size-12 shrink-0 place-items-center rounded-[22%] text-2xl font-bold leading-none text-white"
                style={{ background: `hsl(${meta.hue} 55% 42%)` }}
            >
                {meta.glyph}
            </span>
            <Input id="c-glyph" value={meta.glyph} maxLength={4} className="w-[76px] text-center" onChange={(e) => onMeta({ ...meta, glyph: e.target.value })} />
            <HuePicker hue={meta.hue} onChange={(hue) => onMeta({ ...meta, hue })} />
        </div>
        <Hint>An emoji or one or two letters on a colour.</Hint>
        <FieldLabel htmlFor="c-desc">Description</FieldLabel>
        <Textarea
            id="c-desc"
            value={meta.description}
            maxLength={500}
            className="min-h-[70px]"
            placeholder="What is this community for?"
            onChange={(e) => onMeta({ ...meta, description: e.target.value })}
        />
    </>
);

const Option = ({
    name,
    checked,
    onPick,
    title,
    children,
}: {
    name: string;
    checked: boolean;
    onPick: () => void;
    title: ReactNode;
    children: ReactNode;
}) => (
    <label className={cn("mt-2 flex cursor-pointer gap-2.5 rounded-[10px] border px-3 py-[11px]", checked && "border-ring bg-muted/55")}>
        <input type="radio" name={name} checked={checked} onChange={onPick} className="mt-[3px]" />
        <span>
            <b className="flex items-center gap-1.5 [&_svg]:size-4">{title}</b>
            <span className="text-muted-foreground text-[12.5px]">{children}</span>
        </span>
    </label>
);

export const AccessFields = ({ policy, onPolicy }: { policy: Policy; onPolicy: (policy: Policy) => void }) => (
    <>
        <FieldLabel>Who can see this community?</FieldLabel>
        <Option name="vis" checked={!policy.members_only} onPick={() => onPolicy({ ...policy, members_only: false })} title={<><Globe /> Public</>}>
            Anyone can read, signed in or not.
        </Option>
        <Option name="vis" checked={policy.members_only} onPick={() => onPolicy({ ...policy, members_only: true })} title={<><Lock /> Members only</>}>
            Topics and posts are shown to members. Everyone else sees the name, icon, description and member count.
        </Option>
        <p className="border-warn bg-warn/10 my-3 rounded-r-lg border-l-[3px] px-3 py-2 text-[13px]" data-testid="closed-door">
            <b>Members only is a closed door, not encryption.</b> The app does not show members-only topics and posts to anyone who is
            not a member, but they are not encrypted: they are stored and sent as ordinary text, and whoever runs one of the network's
            nodes could read them. Do not post anything here that must stay secret.
        </p>
        <FieldLabel>Who can join?</FieldLabel>
        <Option name="join" checked={!policy.invite_only} onPick={() => onPolicy({ ...policy, invite_only: false })} title={<><Users /> Anyone</>}>
            Any account can join with one click.
        </Option>
        <Option name="join" checked={policy.invite_only} onPick={() => onPolicy({ ...policy, invite_only: true })} title={<><Mail /> Invite only</>}>
            A person joins by accepting an invitation or opening an invite link.
        </Option>
        <label className="mt-2 flex items-center gap-2">
            <input type="checkbox" checked={policy.members_invite} onChange={(e) => onPolicy({ ...policy, members_invite: e.target.checked })} />
            Members may invite (otherwise only staff)
        </label>
    </>
);
