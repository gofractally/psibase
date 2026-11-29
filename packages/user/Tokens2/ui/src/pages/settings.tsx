import { ChevronDown } from "lucide-react";
import { Link } from "react-router-dom";

import { useWallet } from "@/hooks/use-wallet";
import { tokenName } from "@/lib/wallet";

import { PageContainer } from "@shared/components/page-container";
import { tokens2, usePluginFunctionMutation } from "@shared/lib/plugins";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import {
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
} from "@shared/shadcn/ui/collapsible";
import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";

export const SettingsPage = () => {
    const { wallet } = useWallet();

    // Accepting a token automatically is chosen token by token, on the
    // token's page: there is no switch for all of them. Here they are listed.
    const automatic = wallet.tokenSettings.filter((s) => s.autoAccept);

    // Not followed by a refetch: the setting's event updates the wallet,
    // and the switch shows the wallet.
    const setKeepZero = usePluginFunctionMutation(
        tokens2.settings.setKeepZero,
        {
            toast: {
                loading: "Saving",
                success: "Saved",
                error: "Could not save",
            },
        },
    );

    return (
        <PageContainer className="max-w-xl space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle>Receiving</CardTitle>
                    <CardDescription>
                        What people send you waits until you accept or decline
                        it. Accepting a token is agreeing to its terms, so you
                        choose token by token which ones go straight into your
                        balance: on the token's page, or when you accept it
                        for the first time.
                    </CardDescription>
                </CardHeader>
                <CardContent className="text-sm" data-testid="automatic-tokens">
                    {automatic.length === 0 ? (
                        <p className="text-muted-foreground">
                            You accept no token automatically.
                        </p>
                    ) : (
                        <>
                            <p className="text-muted-foreground">
                                You accept these automatically:
                            </p>
                            <ul className="mt-1 space-y-1">
                                {automatic.map((s) => (
                                    <li key={s.tokenId}>
                                        <Link
                                            to={`/token/${s.tokenId}`}
                                            className="hover:underline"
                                        >
                                            {tokenName(s.tokenId)}
                                        </Link>
                                    </li>
                                ))}
                            </ul>
                        </>
                    )}
                </CardContent>
            </Card>

            <Collapsible>
                <CollapsibleTrigger className="text-muted-foreground flex items-center gap-1 text-sm">
                    Advanced
                    <ChevronDown className="size-4" />
                </CollapsibleTrigger>
                <CollapsibleContent>
                    <Card className="mt-3">
                        <CardHeader>
                            <CardTitle>Storage</CardTitle>
                            <CardDescription>
                                This changes what the network stores for you and
                                nothing you can see.
                            </CardDescription>
                        </CardHeader>
                        <CardContent>
                            <div className="flex items-start justify-between gap-4">
                                <div className="space-y-1">
                                    <Label htmlFor="keep-zero">
                                        Keep emptied balances
                                    </Label>
                                    <p className="text-muted-foreground text-sm">
                                        A balance that reaches zero keeps its
                                        place, which saves the cost of making it
                                        again the next time you receive that
                                        token.
                                    </p>
                                </div>
                                <Switch
                                    id="keep-zero"
                                    checked={wallet.keepZero}
                                    disabled={setKeepZero.isPending}
                                    onCheckedChange={(on) =>
                                        setKeepZero.mutate([on])
                                    }
                                />
                            </div>
                        </CardContent>
                    </Card>
                </CollapsibleContent>
            </Collapsible>
        </PageContainer>
    );
};
