import { useState } from "react";

import { AccountName } from "@/components/account-name";

import { act, useAct, useAgents, useShown } from "@/hooks/use-escrow";
import { memoBytes } from "@/lib/deal";
import { escrow } from "@/lib/plugin";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** The registered agents, and the signed-in account's own registration. */
export const AgentsPage = () => {
    const { user } = useShown();
    const agents = useAgents();
    const [description, setDescription] = useState("");
    const { mutate, isPending } = useAct(() => setDescription(""));

    if (agents.isPending) return <p className="text-muted-foreground">Reading the agents…</p>;
    if (agents.error) return <p className="text-destructive" data-testid="error">{agents.error.message}</p>;
    const list = agents.data.edges.map((e) => e.node);
    const registered = list.some((a) => a.account === user);
    const tooLong = memoBytes(description) > 80;

    return (
        <div className="space-y-6">
            <section className="space-y-2">
                <h2 className="text-lg font-semibold">Agents</h2>
                <p className="text-muted-foreground text-sm">A buyer names one of these accounts when opening a deal. The agent divides what is held if the buyer or the seller files a dispute, and sees nothing of the deal before that.</p>
                {list.length === 0 ? (
                    <p data-testid="no-agents">Nobody is registered yet.</p>
                ) : (
                    <ul className="space-y-2" data-testid="agents">
                        {list.map((a) => (
                            <li key={a.account} data-testid="agent" data-agent={a.account} className="rounded-xl border p-3 text-sm">
                                <AccountName name={a.account} you={a.account === user} />
                                {a.description && <div className="text-muted-foreground mt-1">“{a.description}”</div>}
                            </li>
                        ))}
                    </ul>
                )}
                {agents.data.pageInfo.hasNextPage && <p className="text-muted-foreground text-xs">Only the first 50 are listed.</p>}
            </section>
            <section className="space-y-2">
                {registered ? (
                    <>
                        <p className="text-sm" data-testid="registered">You are registered as an agent.</p>
                        <Button
                            variant="outline"
                            disabled={isPending}
                            data-testid="unregister"
                            onClick={() => mutate(act(escrow.agents.unregister, [], { doing: "Unregistering", done: "You are no longer offered as an agent", failed: "Not unregistered" }))}
                        >
                            Stop being an agent
                        </Button>
                        <p className="text-muted-foreground text-xs">The deals that already name you keep you as their agent.</p>
                    </>
                ) : (
                    <form
                        className="space-y-2"
                        onSubmit={(e) => {
                            e.preventDefault();
                            mutate(act(escrow.agents.register, [description], { doing: "Registering", done: "You are registered as an agent", failed: "Not registered" }));
                        }}
                    >
                        <Label htmlFor="description">What you say of yourself (at most 80 bytes)</Label>
                        <Input id="description" name="description" value={description} onChange={(e) => setDescription(e.target.value)} aria-invalid={tooLong} />
                        <Button type="submit" disabled={isPending || tooLong} data-testid="register">
                            Become an agent
                        </Button>
                    </form>
                )}
            </section>
        </div>
    );
};
