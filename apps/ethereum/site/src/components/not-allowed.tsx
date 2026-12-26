import { useState } from "react";

import { useSession } from "@/hooks/use-session";
import { CANNOT_ASK } from "@/lib/ask-home";
import { refusalOf } from "@/lib/plugin";

/**
 * THE WAY TO ALLOW A NODE THE PERSON HAS NOT ALLOWED. That a host is not
 * allowed is said by the plugin, in its words, where the node is shown;
 * this adds what can be done about it. Allowing a host is Home's to ask
 * the person, never this page's to do: on a press the page asks Home
 * about the hosts that are not allowed, ONCE, and again only on another
 * press (lib/ask-home.ts). Where this network's Home cannot be asked yet,
 * that is said in place of the press. Nothing here for a list with no
 * such host.
 */
export const NotAllowed = ({ nodes, onAllowed, testId = "not-allowed" }: { nodes: readonly { host: string; allowed: boolean | null }[]; onAllowed: () => void; testId?: string }) => {
    const { askHosts } = useSession();
    const [asked, setAsked] = useState<{ busy: boolean; said?: string }>({ busy: false });
    const hosts = [...new Set(nodes.filter((node) => node.allowed === false).map((node) => node.host))];
    if (hosts.length === 0) return null;
    const ask = () => {
        if (!askHosts) return;
        setAsked({ busy: true });
        askHosts(hosts).then(
            (answers) => {
                const allowed = answers.some((answer) => answer.allowed);
                setAsked({ busy: false, said: allowed ? undefined : "Not allowed." });
                if (allowed) onAllowed();
            },
            (error) => setAsked({ busy: false, said: refusalOf(error) }),
        );
    };
    return (
        <div className="note" role="status" data-testid={testId}>
            <span>
                Allowing <b data-testid="not-allowed-hosts">{hosts.join(", ")}</b> is Home&apos;s to ask you.
            </span>
            {askHosts ? (
                <button type="button" className="b q" disabled={asked.busy} onClick={ask} data-testid="ask-home">
                    Ask Home
                </button>
            ) : (
                <span data-testid="cannot-ask">{CANNOT_ASK}</span>
            )}
            {asked.said && <span data-testid="ask-said">{asked.said}</span>}
        </div>
    );
};
