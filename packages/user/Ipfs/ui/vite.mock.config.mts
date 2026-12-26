// THE FAST LOOP: the shipped page over dummy hooks (mockups/shipped.html,
// src/mock/shipped.tsx), served from this folder with nothing built and no
// chain:
//     MOCK_PORT=<a port of your own> yarn vite --config vite.mock.config.mts
// then http://127.0.0.1:<port>/mockups/shipped.html. Loopback only.
import path from "path";
import { type UserConfigFnObject, mergeConfig } from "vite";

import app from "./vite.config.mts";

const port = Number(process.env.MOCK_PORT);
if (!Number.isInteger(port) || port <= 0) throw new Error("MOCK_PORT: say which port (the shared config's own is not this page's)");

const played = path.resolve(__dirname, "src/mock/shared.tsx");

export default ((env) =>
    mergeConfig((app as UserConfigFnObject)(env), {
        plugins: [
            {
                // THE PORT IS THIS CONFIG'S OWN, whatever the shared config names (8081) and whatever order the
                // plugins' `config` are merged in: set here after the shared plugin's, and once more on the
                // resolved config, with `strictPort` so a port in use is an error and never another port.
                // The account menu and the sign-in talk to the supervisor: played (src/mock/shared.tsx).
                name: "mock",
                enforce: "post" as const,
                configResolved(resolved: { server: { host?: string | boolean; port?: number; strictPort?: boolean } }) {
                    Object.assign(resolved.server, { host: "127.0.0.1", port, strictPort: true });
                },
                config: () => ({
                    server: { host: "127.0.0.1", port, strictPort: true },
                    resolve: {
                        alias: [{ find: /^(?:@shared|\.\.\/shared)\/(components\/account-menu|hooks\/use-connect-account)$/, replacement: played }],
                    },
                }),
            },
        ],
    })) satisfies UserConfigFnObject;
