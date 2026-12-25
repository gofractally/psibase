// THE RETURN FROM THE SIGN-IN PAGE with the person's keys for the producer's account (lib/handover-return.ts) comes
// HERE, to a page with nothing else on it, and the page FINISHES BY ITSELF: the admin's consent was the Take press,
// where the passkey was touched and the node took the touch for this one thing, so the hand-over is finished now
// with no further press (lib/handover-finish.ts: the node writes and signs it, the page pushes what it is given).
// Then one thing is said and one button offered. If the admin's consent is no longer good, or anything was refused,
// the page says so in plain words with ONE button, "Hand over", which takes the passkey again and finishes with
// the keys already here. The tab keeps the block that came back (public keys and their proofs) until the hand-over
// is done, so that a tab loaded again is on this page with the same keys. Nothing here is a setting.
//
// ON A NODE WHOSE ADMIN IS A SECRET KEY (gofractally/psibase#3019) the admin's consent is the key where it is the
// passkey's touch above: asked for in its box at the Take press, and again at "Hand over"
// (admin-login/use-vault-touch.ts). Nothing of it is kept between the two.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, KeyRound, Loader2 } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { Button } from "@shared/shadcn/ui/button";
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from "@shared/shadcn/ui/card";

import { useVaultTouch } from "../admin-login/use-vault-touch";
import { wasCancelled } from "../lib/admin-login";
import { vaultContentsKey } from "../configuration/service-secrets";
import { producerStandingKey, useProducerStanding } from "../hooks/use-producer-standing";
import { handoverWords } from "../lib/boot-end";
import { shortId } from "../lib/handover-block";
import { adminFetch } from "../lib/admin-fetch";
import { type Finished, beginAgain, cancelHandover, completeHandover } from "../lib/handover-finish";
import { type Returned, forgetKeys, homeAs, mayFinish, returned } from "../lib/handover-return";
import { keysAreOnChain } from "../lib/producer-account";
import { refusedWords } from "../lib/producer-touch";
import { pushToBlock } from "../lib/push-to-block";
import { vaultAdmin } from "../lib/vault-admin";
import { SetupWrapper } from "./setup-wrapper";

const vault = vaultAdmin();

const post = (path: string, body: unknown): Promise<Response> =>
    fetch(path, { method: "POST", credentials: "same-origin", cache: "no-store", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
/** The signed transaction the node gave, pushed as it is and waited for until it is in a block. */
const push = (transaction: Uint8Array) =>
    pushToBlock((address, init) => adminFetch(address, init as never), siblingUrl(null, "transact", "/push_transaction?wait_for=block"), transaction);

type Phase =
    /** The keys are back and the hand-over is being sent. */
    | "sending"
    /** The keys are back and the admin's consent is no longer good: one press takes the passkey (or the admin's secret key) again. */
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
    // The admin's consent on this node: their passkey touched, or their secret key asked for in its box.
    const vaultTouch = useVaultTouch();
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

    const settle = useCallback(
        async (finished: Finished) => {
            if (finished.is === "done") {
                // (The keys that came back are kept by the tab no longer.)
                forgetKeys(window.sessionStorage);
                await client.invalidateQueries({ queryKey: producerStandingKey });
                return setPhase("done");
            }
            if (finished.is === "lapsed") return setPhase("ready");
            setSaid(finished.words);
            setPhase("failed");
        },
        [client],
    );

    /** The block as it came back, for the node: passed on untouched. */
    const given = useCallback(() => {
        if (back.is !== "keys") throw new Error("no keys");
        const block = back.block;
        return { post, push, state: back.state, block: JSON.parse(back.text) as unknown, already: () => keysAreOnChain(block) };
    }, [back]);

    // THE ONE PRESS: the admin's passkey (or the admin's secret key) again, for the same request, and the keys already here.
    const handOver = useCallback(async () => {
        if (back.is !== "keys" || !contents) return;
        setPhase("sending");
        setSaid("");
        try {
            const finished = await beginAgain({
                ...given(),
                account: back.block.account,
                touch: async () => (contents.development ? undefined : await vaultTouch.touch(vault)),
            });
            // (What the node's vault refuses names a passkey: on a node whose admin is a secret key it is said of the key.)
            await settle(finished.is === "failed" ? { ...finished, words: refusedWords(vaultTouch, finished.words) } : finished);
        } catch (e) {
            const notGiven = vaultTouch.byKey ? "The secret key was not given, so nothing was sent." : "The passkey was not touched, so nothing was sent.";
            setSaid(wasCancelled(e) ? notGiven : e instanceof Error ? e.message : String(e));
            setPhase("failed");
        }
    }, [back, contents, given, settle, vaultTouch]);

    // BY ITSELF, ONCE: under the consent the admin gave at the Take press.
    useEffect(() => {
        if (back.is !== "keys") return;
        if (mayFinish(back.state)) void completeHandover(given()).then(settle);
    }, [back, given, settle]);

    // "CANCEL": the tab keeps nothing of this hand-over any more, the node is told, and the admin is at the dashboard.
    const navigate = useNavigate();
    const cancel = (
        <Button
            variant="link"
            data-testid="handover-cancel"
            onClick={() => {
                if (back.is !== "keys") return;
                void cancelHandover({ post, store: window.sessionStorage, state: back.state }).then(() => navigate("/dashboard", { replace: true }));
            }}
        >
            Cancel
        </Button>
    );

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
<>
                        <Button className="w-full" data-testid="handover-hand-over" disabled={!contents} onClick={() => void handOver()}>
                            Hand over
                        </Button>
                        {cancel}
                    </>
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
<>
                        <Button className="w-full" data-testid="handover-hand-over" disabled={!contents} onClick={() => void handOver()}>
                            Hand over
                        </Button>
                        {cancel}
                    </>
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
