import { Link } from "react-router-dom";

import { useWallet } from "@/hooks/use-wallet";
import { tokenName } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

export const SettingsPage = () => {
    const { wallet } = useWallet();

    // What happens to a token that is sent to the user is chosen token by
    // token, on the token's page: there is no switch for all of them.
    // Here they are listed.
    const automatic = wallet.balances.filter((b) => b.state === "accept");
    const rejected = wallet.balances.filter((b) => b.state === "reject");

    const list = (rows: typeof automatic) => (
        <ul className="mt-1 space-y-1">
            {rows.map((b) => (
                <li key={b.tokenId}>
                    <Link
                        to={`/token/${b.tokenId}`}
                        className="hover:underline"
                    >
                        {tokenName(b.tokenId)}
                    </Link>
                </li>
            ))}
        </ul>
    );

    return (
        <PageContainer className="space-y-4 px-5 pt-1.5 lg:px-7 lg:pt-6">
            <h1 className="text-3xl font-bold tracking-tight">Settings</h1>
            <Card>
                <CardHeader>
                    <CardTitle>Receiving</CardTitle>
                    <CardDescription>
                        What people send you waits until you accept or decline
                        it. Accepting a token is agreeing to its terms, so you
                        choose token by token which ones go straight into your
                        balance, and which nobody may send you: on the token's
                        page, or when you accept it for the first time.
                    </CardDescription>
                </CardHeader>
                <CardContent className="space-y-4 text-sm">
                    <div data-testid="automatic-tokens">
                        {automatic.length === 0 ? (
                            <p className="text-muted-foreground">
                                You accept no token automatically.
                            </p>
                        ) : (
                            <>
                                <p className="text-muted-foreground">
                                    You accept these automatically:
                                </p>
                                {list(automatic)}
                            </>
                        )}
                    </div>
                    {rejected.length > 0 && (
                        <div data-testid="rejected-tokens">
                            <p className="text-muted-foreground">
                                Nobody can send you these:
                            </p>
                            {list(rejected)}
                        </div>
                    )}
                </CardContent>
            </Card>
        </PageContainer>
    );
};
