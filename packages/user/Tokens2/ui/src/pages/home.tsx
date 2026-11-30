import { Actions } from "@/components/actions";
import { Panel, PanelHeading } from "@/components/screen";
import { Banner, Summary, TokenList, tokenRows } from "@/components/token-list";

import { useIsDesktop } from "@/hooks/use-is-desktop";
import { useWallet } from "@/hooks/use-wallet";

import { TokenScreen } from "./token";

/**
 * The first screen answers "what do I have?": one row per token, and
 * anything waiting on a token shows on its row. The newest thing that
 * needs a decision is a banner; a token's own screen has the rest.
 *
 * On a wide window the list is always there, down the left (the layout
 * puts it there), so this place shows a token beside it: the first one,
 * until another is chosen.
 */
export const Home = () => {
    const { user, wallet } = useWallet();
    const desktop = useIsDesktop();
    const rows = tokenRows(wallet, user);

    if (desktop) {
        return rows.length > 0 ? (
            <TokenScreen key={rows[0].tokenId} tokenId={rows[0].tokenId} />
        ) : (
            <div
                className="flex flex-1 flex-col px-2 pt-6"
                data-testid="empty-wallet"
            >
                <div className="px-5 pb-4">
                    <h1 className="text-2xl font-bold tracking-tight">
                        Your wallet is empty
                    </h1>
                    <p className="text-muted-foreground mt-1 max-w-md text-sm">
                        To receive tokens, give the sender your account name,{" "}
                        <span className="font-mono">{user}</span>, or send them
                        a request. To make your own, go to Issue.
                    </p>
                </div>
                <div className="max-w-md">
                    <Actions />
                </div>
            </div>
        );
    }

    return (
        <div className="flex flex-1 flex-col">
            <Summary wallet={wallet} user={user} rows={rows} />
            <Actions />
            <Banner wallet={wallet} user={user} />
            <Panel data-testid="your-tokens">
                <PanelHeading>Your tokens</PanelHeading>
                <TokenList wallet={wallet} user={user} rows={rows} />
            </Panel>
        </div>
    );
};
