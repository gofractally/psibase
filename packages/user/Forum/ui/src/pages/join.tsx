// /c/<slug>/join#<secret>: joining with an invite link. The secret is what
// follows `#`; it is given to the plugin when the user presses, and to
// nothing else.
import { useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";

import { Card, Glyph, Page } from "@/components/bits";
import { useHere } from "@/hooks/use-community";
import { useCommand, useForum } from "@/hooks/use-forum";
import { count } from "@/lib/format";
import { Button } from "@shared/shadcn/ui/button";

export const JoinPage = () => {
    const here = useHere();
    const { plugin, user } = useForum();
    const navigate = useNavigate();
    const { hash } = useLocation();
    const { run, pending } = useCommand();
    // Kept from the first drawing: the address may lose its `#…` while the page is open.
    const [secret] = useState(() => decodeURIComponent(hash.replace(/^#/, "")));
    const c = here.community;
    const join = async () => {
        const sent = await run(() => plugin.call("join_with_link", { community: c.id, secret }));
        if (sent.ok) navigate(here.base, { replace: true });
    };
    return (
        <Page>
            <Card className="mx-auto my-[60px] max-w-[520px] p-7 text-center" data-testid="join">
                <Glyph of={c} size={64} className="mx-auto mb-3.5" />
                <h1 className="text-xl font-semibold">{c.name}</h1>
                <p className="text-muted-foreground my-3">{c.description}</p>
                <p className="text-muted-foreground my-3 tabular-nums">{count(c.members)} members</p>
                {user === undefined ? null : here.isMember ? (
                    <>
                        <p className="my-3">You are already a member.</p>
                        <Button asChild>
                            <Link to={here.base}>Open {c.name}</Link>
                        </Button>
                    </>
                ) : !user ? (
                    <p className="text-muted-foreground">Sign in, then open this link again to join.</p>
                ) : !secret ? (
                    <>
                        <p className="my-3 font-medium" data-testid="join-incomplete">
                            This invite link is incomplete.
                        </p>
                        <p className="text-muted-foreground">Part of it was lost on the way here. Ask the person who sent it to send the link again.</p>
                    </>
                ) : (
                    <>
                        <p className="my-3">You have an invite link to this community.</p>
                        <Button size="lg" disabled={pending} onClick={() => void join()}>
                            {pending ? "Joining, waiting for a block…" : `Join ${c.name}`}
                        </Button>
                    </>
                )}
            </Card>
        </Page>
    );
};
