import { Actions } from "@/components/actions";
import { AccountName } from "@/components/said";
import { Panel, PanelHeading } from "@/components/screen";
import {
    Banner,
    Summary,
    TokenList,
    tokenRows,
    waitingTokens,
} from "@/components/token-list";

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
    const { user, view, home } = useWallet();
    const desktop = useIsDesktop();
    const rows = tokenRows(view.accounts);

    if (desktop) {
        const first = rows[0]?.balance.token.id;
        return first !== undefined ? (
            <TokenScreen key={first} tokenId={first} />
        ) : (
            <div
                className="flex flex-1 flex-col px-2 pt-6"
                data-testid="empty-wallet"
            >
                <div className="px-5 pb-4">
                    <h1 className="text-2xl font-bold tracking-tight">
                        {home.empty}
                    </h1>
                    <p className="text-muted-foreground mt-1 max-w-md text-sm">
                        To receive tokens, give the sender your account name,{" "}
                        <AccountName name={user} />, or send them a request. To
                        make your own, go to Issue.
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
            <Summary home={home} />
            <Actions />
            <Banner home={home} />
            <Panel data-testid="your-tokens">
                <PanelHeading>Your tokens</PanelHeading>
                <TokenList
                    home={home}
                    rows={rows}
                    waiting={waitingTokens(view.waiting)}
                />
            </Panel>
        </div>
    );
};
