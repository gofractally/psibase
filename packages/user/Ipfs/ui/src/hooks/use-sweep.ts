// The sweep at open, when the page is idle: once for each account signed in here while the page is open
// (../lib/sweep.ts says what it does and where it keeps when it last did). The page asks its own plugin, which
// reaches a host by the one path (the supervisor's): nothing here contacts a host.
import { useEffect } from "react";

import type { HostsPlugin } from "@psibase/host-stores";

import type { FilesPlugin } from "@/lib/plugin";
import { sweepPass, whenIdle } from "@/lib/sweep";

export function useSweep(plugin: FilesPlugin, user: string | undefined) {
    useEffect(() => {
        if (!user) return;
        let off = false;
        const hosts = plugin as unknown as HostsPlugin;
        const stop = whenIdle(() => {
            void (async () => {
                try {
                    const done = await sweepPass({
                        account: user,
                        domains: () => hosts.call("my_host_domains", {}),
                        sweep: async (domain) => {
                            if (off) throw new Error("the page moved on");
                            return hosts.call("sweep_host", { domain });
                        },
                        kept: window.localStorage,
                        now: () => Date.now(),
                    });
                    for (const host of done) if (host.state === "left") console.debug(`Files: ${host.domain} was not swept this time: ${host.why}`);
                } catch (e) {
                    // Nothing swept this time; the next opening tries again.
                    console.debug("Files: no sweep this time:", e);
                }
            })();
        });
        return () => {
            off = true;
            stop();
        };
    }, [plugin, user]);
}
