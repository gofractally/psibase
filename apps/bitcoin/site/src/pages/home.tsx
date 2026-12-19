import { BridgeSection } from "@/components/bridge";
import { Notice } from "@/components/ui";
import { WalletSection } from "@/components/wallet-section";

import { isMock } from "@/lib/keys-select";

/**
 * THE WALLET SCREEN, the app's first: a person's own bitcoin, on Bitcoin,
 * and nothing else. What the bridge holds for the account is the Bridge
 * screen: the two are different things, held differently, and are never
 * shown as one list of figures.
 */
export const WalletPage = () => (
    <div className="flex flex-1 flex-col">
        <WalletSection />
    </div>
);

/** (The demo keys are nobody's account: there is no bridge and no relay to show for them.) */
export const NoAccount = () => (
    <div className="px-5 pt-6 lg:px-8">
        <Notice>The demo keys are nobody&apos;s account on this network: there is nothing of the bridge to show.</Notice>
    </div>
);

/** THE BRIDGE SCREEN: the token the bridge holds for the account, the two ways to move bitcoin, what is on its way. */
export const BridgePage = () => <div className="flex flex-1 flex-col">{isMock() ? <NoAccount /> : <BridgeSection />}</div>;
