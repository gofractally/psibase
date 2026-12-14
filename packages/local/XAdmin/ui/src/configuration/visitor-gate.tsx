// VISITORS: whether somebody who is signed in to nothing sees anything on
// this network through this node (src/lib/visitor-gate.ts). One switch,
// which shows what the node says and changes it when pressed.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";

import { nodeVisitorGate as gate } from "../lib/node-visitor-gate";

export const visitorGateKey = ["x-http", "identity-gate"] as const;

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const VisitorGateContent = () => {
    const client = useQueryClient();
    const { data: required, error } = useQuery({
        queryKey: visitorGateKey,
        queryFn: () => gate.required(),
    });
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");

    const change = async (on: boolean) => {
        setBusy(true);
        setSaid("");
        try {
            const now = await gate.set(on);
            client.setQueryData(visitorGateKey, now);
            setSaid(
                now
                    ? "Visitors must now sign in."
                    : "Anybody can now see this network without signing in.",
            );
        } catch (e) {
            setSaid(words(e));
            void client.invalidateQueries({ queryKey: visitorGateKey });
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="space-y-3" data-testid="visitor-gate-settings">
            <div>
                <h3 className="text-lg font-semibold tracking-tight">
                    Visitors
                </h3>
            </div>
            <div className="grid max-w-xl gap-1.5">
                <div className="flex items-center gap-3">
                    <Switch
                        id="visitor-gate"
                        data-testid="visitor-gate"
                        checked={required === true}
                        disabled={busy || required === undefined}
                        onCheckedChange={(on) => void change(on)}
                    />
                    <Label htmlFor="visitor-gate">
                        Visitors must sign in to see anything on this network
                    </Label>
                </div>
                <p className="text-muted-foreground text-xs">
                    On: somebody who is not signed in is sent to the sign-in
                    page, and the apps answer them nothing. Off: anybody
                    can open the apps&apos; pages and read what they show.
                    Signing up and signing in work either way. This is this
                    node&apos;s own setting, and it is kept when the node
                    restarts.
                </p>
                {required === undefined && (
                    <p className="text-sm" data-testid="visitor-gate-unknown">
                        {error
                            ? `The node did not say whether visitors must sign in (${words(error)}).`
                            : "Asking the node."}
                    </p>
                )}
                {said && (
                    <p className="text-sm" data-testid="visitor-gate-said">
                        {said}
                    </p>
                )}
            </div>
        </div>
    );
};
