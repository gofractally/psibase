// Runtime is supplied by the chain's /common/common-lib.js, as in the other
// psibase UIs. Keep this small type surface independent of build-time SDK internals.
export interface Supervisor {
    functionCall(args: {
        service: string;
        intf: string;
        method: string;
        params: unknown[];
        plugin?: string;
    }): Promise<any>;
}
export function getSupervisor(): Supervisor;
/** The account module: only the address of the network's front page is used here. */
export const account: { links: { home(): string } };
