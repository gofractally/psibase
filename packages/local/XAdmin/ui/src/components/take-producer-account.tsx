// "TAKE THE PRODUCER ACCOUNT WITH YOUR PASSKEY": the press that sends the
// person, in this tab, to the network's sign-in page for their passkey's
// keys for the producer's account, to come back here with them
// (lib/handover-return.ts). THE PRESS IS THE ADMIN'S CONSENT: their passkey
// is touched here (on a node whose admin is a secret key, the key is asked
// for here: admin-login/use-vault-touch.ts) and the touch is given to the
// node at once, which spends it on the one signature the hand-over needs
// (x-admin, POST /handover/begin). The page keeps nothing of it.
//
// (The passkey of the button's words is the one the account is handed to,
// made at the sign-in page: not the admin's way into this node.)
import { useState } from "react";

import { postJson, siblingUrl } from "@psibase/common-lib";

import { Button } from "@shared/shadcn/ui/button";

import { useVaultTouch } from "../admin-login/use-vault-touch";
import { wasCancelled } from "../lib/admin-login";
import { BEGIN_PATH, REQUEST, forgetRequest, requestKeys } from "../lib/handover-return";
import { refusedWords } from "../lib/producer-touch";
import { vaultAdmin } from "../lib/vault-admin";

const vault = vaultAdmin();

/** `label`: the button's words where the place it stands has its own (the boot's end names the account). */
export const TakeProducerAccount = ({ producer, size, label }: { producer: string; size?: "sm" | "default"; label?: string }) => {
    // The admin's consent on this node: their passkey touched, or their secret key asked for in its box.
    const vaultTouch = useVaultTouch();
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");
    const go = async () => {
        setBusy(true);
        setSaid("");
        try {
            // (A test node asks for no touch.)
            const touch = (await vault.contents()).development ? undefined : await vaultTouch.touch(vault);
            const to = requestKeys({
                store: window.sessionStorage,
                random: (bytes) => crypto.getRandomValues(bytes),
                now: Date.now(),
                account: producer,
                signIn: siblingUrl(null, "supervisor"),
                own: window.location.origin,
            });
            // THE NODE IS GIVEN THE TOUCH NOW, with the request: it is used up there, and the sign-in page offers
            // nothing for a request this node does not say its admin page has out.
            try {
                await postJson(BEGIN_PATH, { account: producer, state: new URL(to).searchParams.get(REQUEST.state), ...(touch ? { touch } : {}) });
            } catch (e) {
                forgetRequest(window.sessionStorage);
                throw e;
            }
            window.location.assign(to);
        } catch (e) {
            const notGiven = vaultTouch.byKey ? "The secret key was not given, so nothing was started." : "The passkey was not touched, so nothing was started.";
            // (What the node's vault refuses names a passkey: on a node whose admin is a secret key it is said of the key.)
            setSaid(wasCancelled(e) ? notGiven : `The request could not be started: ${refusedWords(vaultTouch, e instanceof Error ? e.message : String(e))}`);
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
