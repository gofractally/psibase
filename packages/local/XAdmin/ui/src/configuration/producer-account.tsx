// THE PRODUCER ACCOUNT: the chain account this node produces blocks as,
// which owns the network's own accounts through `root`. A chain made here
// starts with it HELD BY THIS NODE (a key in the node's vault signs for it,
// after a touch of the admin's passkey). Here is how it stands, and, while
// the node holds it, the one way to take it: "Take <producer> with your
// passkey" (components/take-producer-account.tsx), which goes to the
// sign-in page for a passkey's keys and comes back to a page of its own
// that finishes (pages/handover-page.tsx). After that, nothing on this page
// signs as it.
import { TakeProducerAccount } from "../components/take-producer-account";
import { useProducerStanding } from "../hooks/use-producer-standing";
import { takeLabel } from "../lib/boot-end";
import { standingWords } from "../lib/producer-standing";

export const ProducerAccountContent = () => {
    const { producer, standing } = useProducerStanding();
    if (producer === "" || standing === undefined) return null;
    return (
        <div className="space-y-4" data-testid="producer-account" data-standing={standing}>
            <div>
                <h3 className="text-lg font-semibold tracking-tight">Producer account</h3>
                <p className="text-sm" data-testid="producer-standing">
                    {standingWords(standing, producer)}
                </p>
            </div>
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
                        <TakeProducerAccount producer={producer} size="sm" label={takeLabel(producer)} />
                    </div>
                    <p className="text-muted-foreground text-xs">
                        Your passkey is asked for here first: this press is
                        your consent. It then takes you to the sign-in page
                        to make {producer}&apos;s passkey, and back here,
                        where the account is handed over by itself.
                    </p>
                </div>
            )}
        </div>
    );
};
