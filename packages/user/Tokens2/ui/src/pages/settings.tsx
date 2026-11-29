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

    // Neither is followed by a refetch: the setting's event updates the
    // wallet, and the switch shows the wallet.
    const setAutoAccept = usePluginFunctionMutation(
        tokens2.settings.setAutoAccept,
        {
            toast: {
                loading: "Saving",
                success: "Saved",
                error: "Could not save",
            },
        },
    );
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
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4">
                        <div className="space-y-1">
                            <Label htmlFor="auto-accept">
                                Accept incoming transfers automatically
                            </Label>
                            <p className="text-muted-foreground text-sm">
                                When this is on, what people send you goes
                                straight into your balance; when it is off, it
                                waits until you accept or decline it.
                            </p>
                        </div>
                        <Switch
                            id="auto-accept"
                            checked={wallet.autoAccept}
                            disabled={setAutoAccept.isPending}
                            onCheckedChange={(on) => setAutoAccept.mutate([on])}
                        />
                    </div>
                    {wallet.tokenSettings.length > 0 && (
                        <div className="text-sm">
                            <p className="text-muted-foreground">
                                These tokens have their own setting:
                            </p>
                            <ul className="mt-1 space-y-1">
                                {wallet.tokenSettings.map((s) => (
                                    <li key={s.tokenId}>
                                        <Link
                                            to={`/token/${s.tokenId}`}
                                            className="hover:underline"
                                        >
                                            {tokenName(s.tokenId)}
                                        </Link>
                                        :{" "}
                                        {s.autoAccept
                                            ? "accepted automatically"
                                            : "waits for you"}
                                    </li>
                                ))}
                            </ul>
                        </div>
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
