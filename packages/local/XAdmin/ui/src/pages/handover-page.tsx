// THE RETURN FROM THE SIGN-IN PAGE with the person's keys for the producer's account (lib/handover-return.ts) comes
// HERE, to a page with nothing else on it, and the page FINISHES BY ITSELF: the admin's consent was the Take press,
// where the passkey was touched for it, so the hand-over is sent now with no further press. Then one thing is said
// and one button offered. Whatever goes wrong is said in plain words with one button. Nothing here is a setting.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, KeyRound, Loader2 } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { Button } from "@shared/shadcn/ui/button";
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from "@shared/shadcn/ui/card";

import { wasCancelled } from "../lib/admin-login";
import { vaultContentsKey } from "../configuration/service-secrets";
import { producerStandingKey, useProducerStanding } from "../hooks/use-producer-standing";
import { handoverWords } from "../lib/boot-end";
import { shortId } from "../lib/handover-block";
import { FINISH_PATH, type HeldTouch, type Returned, homeAs, mayFinish, returned } from "../lib/handover-return";
import { handOver } from "../lib/producer-account";
import { vaultAdmin } from "../lib/vault-admin";
import { SetupWrapper } from "./setup-wrapper";

const vault = vaultAdmin();

type Phase =
    /** The keys are back and the hand-over is being sent. */
    | "sending"
    /** The keys are back and the node's vault wants the admin's passkey now: one press. */
    | "ready"
    | "done"
    | "failed"
    /** A link this tab did not ask for. */
    | "refused"
    /** Nothing came back with this load. */
    | "nothing";

const Page = ({ phase, icon, title, children, footer }: { phase: Phase; icon: ReactNode; title: string; children?: ReactNode; footer?: ReactNode }) => (
    <SetupWrapper>
        <div className="flex h-full items-center">
            <Card className="mx-auto mt-4 w-[400px] max-w-full" data-testid="handover-page" data-phase={phase}>
                <CardHeader>
                    <div className="mx-auto">{icon}</div>
                    <CardTitle data-testid="handover-title">{title}</CardTitle>
                    {children}
                </CardHeader>
                {footer && <CardFooter className="flex flex-col items-center gap-2">{footer}</CardFooter>}
            </Card>
        </div>
    </SetupWrapper>
);

const Ids = ({ ids }: { ids?: { owner: string; active: string } }) =>
    ids ? (
        <ul className="text-muted-foreground text-xs" data-testid="handover-ids">
            <li data-testid="producer-key-owner">owner: {ids.owner}</li>
            <li data-testid="producer-key-active">active: {ids.active}</li>
        </ul>
    ) : null;

export const HandoverPage = () => {
    const client = useQueryClient();
    // (What the load found, read once: main.tsx took it out of the address before the router saw it.)
    const [back] = useState<Returned>(returned);
    const { producer, standing } = useProducerStanding();
    const { data: contents } = useQuery({ queryKey: vaultContentsKey, queryFn: () => vault.contents() });
    const [phase, setPhase] = useState<Phase>(back.is === "keys" ? "sending" : back.is === "refused" ? "refused" : "nothing");
    const [ids, setIds] = useState<{ owner: string; active: string }>();
    const [said, setSaid] = useState("");

    useEffect(() => {
        if (back.is !== "keys") return;
        void Promise.all([shortId(back.block.owner.key), shortId(back.block.active.key)]).then(([owner, active]) => setIds({ owner, active }));
    }, [back]);

    const send = useCallback(
        async (touch?: HeldTouch) => {
            if (back.is !== "keys" || !contents) return;
            setPhase("sending");
            setSaid("");
            try {
                await handOver({ producer: back.block.account, block: back.block, passkeys: navigator.credentials, development: contents.development, progress: () => undefined, touch });
                // (No request for the keys is out any more.)
                void fetch(FINISH_PATH, { method: "POST" }).catch(() => undefined);
                await client.invalidateQueries({ queryKey: producerStandingKey });
                setPhase("done");
            } catch (e) {
                setSaid(wasCancelled(e) ? "The passkey was not touched, so nothing was sent." : e instanceof Error ? e.message : String(e));
                setPhase("failed");
            }
        },
        [back, contents, client],
    );

    // BY ITSELF, ONCE: with the touch the admin gave at the Take press (or on a test node, which asks for none).
    // Without one that is still good, the page waits for one press.
    useEffect(() => {
        if (back.is !== "keys" || !contents) return;
        if (!contents.development && !back.touch) return void setPhase((now) => (now === "sending" ? "ready" : now));
        if (mayFinish(back.state)) void send(back.touch);
    }, [back, contents, send]);

    const words = handoverWords(back.is === "keys" ? back.block.account : producer);
    const dashboard = (
        <Button asChild variant="link" data-testid="handover-dashboard">
            <Link to="/dashboard">Admin dashboard</Link>
        </Button>
    );

    if (phase === "refused" && back.is === "refused")
        return (
            <Page phase={phase} icon={<CircleAlert className="h-12 w-12" />} title={words.refusedTitle} footer={dashboard}>
                <CardDescription data-testid="producer-return-refused">{back.words}</CardDescription>
            </Page>
        );
    if (phase === "nothing") {
        // (A load with nothing to finish: the page of an account that is handed over says so; otherwise there is
        // nothing to show here.)
        if (standing === undefined) return null;
        if (standing !== "handed-over") return <Navigate to="/dashboard" replace />;
    }
    if (phase === "sending")
        return (
            <Page phase={phase} icon={<Loader2 className="h-12 w-12 animate-spin" />} title={words.sending}>
                <Ids ids={ids} />
            </Page>
        );
    if (phase === "ready")
        return (
            <Page
                phase={phase}
                icon={<KeyRound className="h-12 w-12" />}
                title={words.ready}
                footer={
                    <Button className="w-full" data-testid="handover-hand-over" onClick={() => void send()}>
                        Hand over
                    </Button>
                }
            >
                <Ids ids={ids} />
            </Page>
        );
    if (phase === "failed")
        return (
            <Page
                phase={phase}
                icon={<CircleAlert className="h-12 w-12" />}
                title={words.failed}
                footer={
                    <Button className="w-full" data-testid="handover-try-again" onClick={() => void send()}>
                        Try again
                    </Button>
                }
            >
                <CardDescription data-testid="handover-said">{said}</CardDescription>
                <Ids ids={ids} />
            </Page>
        );
    return (
        <Page
            phase="done"
            icon={<CircleCheck className="h-12 w-12" />}
            title={words.done}
            footer={
                <>
                    <Button asChild className="w-full" data-testid="handover-open-home">
                        <a href={homeAs(siblingUrl(null, "supervisor"), back.is === "keys" ? back.block.account : producer)}>{words.openHome}</a>
                    </Button>
                    {dashboard}
                </>
            }
        >
            <Ids ids={ids} />
        </Page>
    );
};
