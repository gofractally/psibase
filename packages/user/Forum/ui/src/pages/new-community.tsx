// Start a community: the user becomes its owner.
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";

import { AccessFields, MetaFields, type Policy } from "@/components/community-form";
import { Page } from "@/components/bits";
import { useCommand, useForum } from "@/hooks/use-forum";
import type { Meta } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";

export const NewCommunity = () => {
    const { plugin, user } = useForum();
    const navigate = useNavigate();
    const { run, pending } = useCommand();
    const [meta, setMeta] = useState<Meta>({ name: "", glyph: "✦", hue: 258, description: "" });
    const [slug, setSlug] = useState("");
    const [policy, setPolicy] = useState<Policy>({ members_only: false, invite_only: false, members_invite: false });
    if (user === undefined) return <Page className="text-muted-foreground">Loading…</Page>;
    if (!user) return <Page className="text-muted-foreground">Sign in to start a community.</Page>;
    const ready = meta.name.trim() !== "" && /^[a-z0-9-]{3,24}$/.test(slug);
    const create = async () => {
        const made = await run(() => plugin.call("create_community", { slug, meta: { ...meta, name: meta.name.trim() }, ...policy }));
        // Its address is the one just typed: nothing of the answer is used.
        if (made.ok) navigate(`/c/${slug}`);
    };
    return (
        <Page className="mx-auto w-full max-w-[680px]">
            <h1 className="text-2xl font-semibold tracking-tight">Start a community</h1>
            <p className="text-muted-foreground mt-1">You become its admin. You can appoint moderators once people join.</p>
            <MetaFields meta={meta} onMeta={setMeta} slug={slug} onSlug={setSlug} />
            <AccessFields policy={policy} onPolicy={setPolicy} />
            {/* (The way on is in view whatever the length of the form: the bar stays at the foot of the window.) */}
            <div className="bg-background sticky bottom-0 z-10 -mx-6 mt-[18px] flex items-center gap-2.5 border-t px-6 py-3" data-testid="create-bar">
                <Button asChild variant="outline" size="lg">
                    <Link to="/">Cancel</Link>
                </Button>
                <span className="flex-1" />
                <Button size="lg" disabled={!ready || pending} onClick={() => void create()}>
                    {pending ? "Creating, waiting for a block…" : "Create community"}
                </Button>
            </div>
        </Page>
    );
};
