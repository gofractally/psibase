// THE PRODUCER ACCOUNT: the chain account this node produces blocks as,
// which owns the network's own accounts through `root`. A chain made here
// starts with it HELD BY THIS NODE (a key in the node's vault signs for it,
// after a touch of the admin's passkey). This block hands it to keys of the
// person's own passkey, which the sign-in page gives them as one block of
// text to paste here. After that, nothing on this page signs as it.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import { Textarea } from "@shared/shadcn/ui/textarea";

import { producerStandingKey, useProducerStanding } from "../hooks/use-producer-standing";
import { wasCancelled } from "../lib/admin-login";
import { TakeProducerAccount } from "../components/take-producer-account";
import { type HandoverBlock, parseHandoverBlock, shortId } from "../lib/handover-block";
import { FINISH_PATH, forgetReturned, returned } from "../lib/handover-return";
import { handOver } from "../lib/producer-account";
import { standingWords } from "../lib/producer-standing";
import { vaultAdmin } from "../lib/vault-admin";
import { vaultContentsKey } from "./service-secrets";

const vault = vaultAdmin();
const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const ProducerAccountContent = () => {
    const client = useQueryClient();
    const { producer, standing } = useProducerStanding();
    const { data: contents } = useQuery({
        queryKey: vaultContentsKey,
        queryFn: () => vault.contents(),
    });
    // (Back from the sign-in page with the keys this tab asked for: they are
    // what a paste would be, and are shown as one. A link this tab did not
    // ask for is said, and nothing of it is shown.)
    const [back] = useState(returned);
    const [pasted, setPasted] = useState(back.is === "keys" ? back.text : "");
    useEffect(() => forgetReturned(), []);
    const [block, setBlock] = useState<HandoverBlock>();
    const [ids, setIds] = useState<{ owner: string; active: string }>();
    const [refused, setRefused] = useState("");
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");

    useEffect(() => {
        let current = true;
        setBlock(undefined);
        setIds(undefined);
        setRefused("");
        if (pasted.trim() === "" || producer === "") return;
        try {
            const read = parseHandoverBlock(pasted, producer);
            void Promise.all([shortId(read.owner.key), shortId(read.active.key)]).then(([owner, active]) => {
                if (!current) return;
                setBlock(read);
                setIds({ owner, active });
            });
        } catch (e) {
            setRefused(words(e));
        }
        return () => {
            current = false;
        };
    }, [pasted, producer]);

    if (producer === "" || standing === undefined) return null;

    const send = async () => {
        setBusy(true);
        setSaid("");
        try {
            await handOver({
                producer,
                block: block!,
                passkeys: navigator.credentials,
                development: contents!.development,
                progress: setSaid,
            }).catch((e) => {
                if (wasCancelled(e)) throw new Error("The passkey was not touched: nothing was sent.");
                throw e;
            });
            setSaid("");
            setPasted("");
            // (No request for the keys is out any more, whichever way they came.)
            void fetch(FINISH_PATH, { method: "POST" }).catch(() => undefined);
            await client.invalidateQueries({ queryKey: producerStandingKey });
        } catch (e) {
            setSaid(words(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="space-y-4" data-testid="producer-account" data-standing={standing} data-returned={back.is}>
            <div>
                <h3 className="text-lg font-semibold tracking-tight">Producer account</h3>
                <p className="text-sm" data-testid="producer-standing">
                    {standingWords(standing, producer)}
                </p>
            </div>
            {back.is === "refused" && (
                <p className="text-sm" data-testid="producer-return-refused">
                    {back.words}
                </p>
            )}
            {standing === "held" && (
                <div className="grid max-w-xl gap-3 rounded-md border p-3">
                    <p className="text-muted-foreground text-sm">
                        Hand it to your own passkey so that you can act as it
                        in Home: upgrade apps, change settings. After this,
                        this page can no longer open sign-up, pay the sign-up
                        account or pay the miner&apos;s pot for you: do those
                        first; afterwards you send as the producer account
                        from your Wallet.
                    </p>
                    <div>
                        <TakeProducerAccount producer={producer} size="sm" />
                    </div>
                    <p className="text-muted-foreground text-xs">
                        It takes you to the sign-in page, which shows your
                        passkey&apos;s keys for {producer}, and back here
                        with them. Nothing changes until you press Hand
                        over.
                    </p>
                    <p className="text-muted-foreground text-xs">
                        Or by hand, from a browser where you have an account
                        of your own: in Home, press your name, then
                        &quot;＋ Another account&quot;; choose &quot;Recover
                        an account&quot;, type {producer}, and choose
                        &quot;Show this passkey&apos;s keys for {producer}
                        &quot;. Copy the block it shows and paste it here.
                    </p>
                    <div className="grid gap-1">
                        <Label htmlFor="producer-keys">Your passkey&apos;s keys for {producer}</Label>
                        <Textarea
                            id="producer-keys"
                            data-testid="producer-keys"
                            rows={3}
                            value={pasted}
                            onChange={(e) => setPasted(e.target.value)}
                        />
                    </div>
                    {refused && (
                        <p className="text-sm" data-testid="producer-keys-refused">
                            {refused}
                        </p>
                    )}
                    {block && ids && (
                        <div className="text-sm" data-testid="producer-keys-read">
                            <p>
                                For the account <b>{block.account}</b>. Compare
                                each short ID with the one the sign-in page
                                shows:
                            </p>
                            <ul>
                                <li data-testid="producer-key-owner">
                                    owner #{String(block.owner.seq)}: <code>{ids.owner}</code>
                                </li>
                                <li data-testid="producer-key-active">
                                    active #{String(block.active.seq)}: <code>{ids.active}</code>
                                </li>
                            </ul>
                        </div>
                    )}
                    <div>
                        <Button
                            type="button"
                            size="sm"
                            disabled={busy || !block || !ids || !contents}
                            data-testid="producer-hand-over"
                            onClick={() => void send()}
                        >
                            Hand over
                        </Button>
                    </div>
                    {said && (
                        <p className="text-sm" data-testid="producer-said">
                            {said}
                        </p>
                    )}
                </div>
            )}
        </div>
    );
};
