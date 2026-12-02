// The legacy supervisor, started as its own frame's startup starts it
// (main.ts): the client key first, then the Supervisor. For the host-only
// frame (host-entry.ts), which imports this file only when it needs the
// legacy path: a token the direct reader could not answer, or a signature.
import { loadClientKey } from "./client-key";
import { createDeviceStorage } from "./device-storage";
import { Supervisor } from "./supervisor";

export const startLegacySupervisor = async (): Promise<Supervisor> => {
    await loadClientKey(createDeviceStorage());
    return new Supervisor();
};
