import { useForgetReader, useReaders } from "@/hooks/use-readers";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

/**
 * "Apps that can read your balances": the read grants the user gave on
 * this device (`APP-READ-GRANT.md`), each with Revoke. An app the user
 * refused is listed too, so that it can be let ask again.
 */
export const ReadersCard = ({ user }: { user: string }) => {
    const readers = useReaders(user);
    const forget = useForgetReader(user);
    const rows = readers.data ?? [];
    return (
        <Card data-testid="readers">
            <CardHeader>
                <CardTitle>Apps that can read your balances</CardTitle>
                <CardDescription>
                    An app you allowed reads, on this device, your balances,
                    what waits for you to accept, and which tokens you have
                    accepted or rejected, without asking you each time. It
                    is this device's record, for this account: on another
                    device the app asks again. The wallet cannot see what an
                    app does with what it read.
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4 text-sm">
                {readers.isError ? (
                    <p className="text-destructive">
                        The list could not be read.
                    </p>
                ) : readers.isPending ? (
                    <p className="text-muted-foreground">Reading</p>
                ) : rows.length === 0 ? (
                    <p className="text-muted-foreground" data-testid="readers-none">
                        No app reads your balances.
                    </p>
                ) : (
                    <ul className="space-y-3">
                        {rows.map((reader) => (
                            <li
                                key={reader.app}
                                data-testid="reader-row"
                                data-app={reader.app}
                                data-allowed={reader.allowed}
                                className="flex items-center justify-between gap-3"
                            >
                                <div>
                                    <div className="font-semibold">
                                        {reader.app}
                                    </div>
                                    <div className="text-muted-foreground text-xs">
                                        {reader.allowed
                                            ? "Reads your balances, what waits for you to accept, and which tokens you have accepted or rejected."
                                            : "You said no. It is not asked about again until you forget this."}
                                    </div>
                                </div>
                                <Button
                                    size="sm"
                                    variant="outline"
                                    disabled={forget.isPending}
                                    onClick={() => forget.mutate(reader.app)}
                                >
                                    {reader.allowed ? "Revoke" : "Forget"}
                                </Button>
                            </li>
                        ))}
                    </ul>
                )}
                {forget.isError && (
                    <p className="text-destructive">
                        {forget.error instanceof Error
                            ? forget.error.message
                            : "That could not be done."}
                    </p>
                )}
            </CardContent>
        </Card>
    );
};
