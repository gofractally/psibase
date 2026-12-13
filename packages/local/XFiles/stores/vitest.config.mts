import { defineConfig } from "vitest/config";

// Without a browser, a node or a chain: the hosts are played (src/testing/fake-host.ts). The walk against running
// nodes (src/walk.live.test.ts) runs only where it is asked for (XFILES_WALK=1).
export default defineConfig({
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
