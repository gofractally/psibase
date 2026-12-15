// "TAKE THE PRODUCER ACCOUNT WITH YOUR PASSKEY": the press that sends the
// person, in this tab, to the network's sign-in page for their passkey's
// keys for the producer's account, to come back here with them
// (lib/handover-return.ts). Nothing is sent to the chain by it: the
// hand-over is a press of its own, after the keys are back and shown.
import { useState } from "react";

import { postJson, siblingUrl } from "@psibase/common-lib";

import { Button } from "@shared/shadcn/ui/button";

import { wasCancelled } from "../lib/admin-login";
import { BEGIN_PATH, REQUEST, requestKeys } from "../lib/handover-return";
import { vaultAdmin } from "../lib/vault-admin";

const vault = vaultAdmin();

/** `label`: the button's words where the place it stands has its own (the boot's end names the account). */
export const TakeProducerAccount = ({ producer, size, label }: { producer: string; size?: "sm" | "default"; label?: string }) => {
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");
    const go = async () => {
        setBusy(true);
        setSaid("");
        try {
            // THIS PRESS IS THE ADMIN'S CONSENT TO THE HAND-OVER: the node's vault signs as the producer's
            // account only after a touch of the admin's passkey, and it is taken here, at the press, so that the
            // return can finish by itself (lib/handover-return.ts, `HeldTouch`). A test node asks for none.
            const touch = (await vault.contents()).development ? undefined : await vault.touch(navigator.credentials);
            const to = requestKeys({
                touch,
                store: window.sessionStorage,
                random: (bytes) => crypto.getRandomValues(bytes),
                now: Date.now(),
                account: producer,
                signIn: siblingUrl(null, "supervisor"),
                own: window.location.origin,
            });
            // THE NODE IS TOLD FIRST: the sign-in page offers nothing for a
            // request this node does not say its admin page has out.
            await postJson(BEGIN_PATH, { account: producer, state: new URL(to).searchParams.get(REQUEST.state) });
            window.location.assign(to);
        } catch (e) {
            setSaid(wasCancelled(e) ? "The passkey was not touched, so nothing was started." : `The request could not be started: ${e instanceof Error ? e.message : String(e)}`);
            setBusy(false);
        }
    };
    return (
        <>
            <Button type="button" size={size} disabled={busy} data-testid="producer-take" onClick={() => void go()}>
                {label ?? "Take the producer account with your passkey"}
            </Button>
            {said && (
                <p className="text-sm" data-testid="producer-take-said">
                    {said}
                </p>
            )}
        </>
    );
};
