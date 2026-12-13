// THE LIVE DATA LAYER: what the dock's own Settings frame (src/settings/mount.ts) reads and writes. Each hook of
// `Data` (api.ts) is answered by exactly one of two files: src/settings/real.ts, from what the dock holds today (the
// account's settings in its sealed file, the dock's list of apps), or src/settings/stubs.ts, which answers nothing
// and says who is to build it. The screens are reviewed with `dummy.ts`.
import { settingsHost } from "../settings/host";
import { realHooks } from "../settings/real";
import { stubs } from "../settings/stubs";
import type { Data } from "./api";

export const data: Data = { ...stubs, ...realHooks(settingsHost) };
