import { clientPlugin } from "@psibase/common-lib";

import type { BlockLog } from "./block-log";

type Methods = {
    read: { args: { query: Uint8Array }; result: Uint8Array };
};

let shared: BlockLog | undefined;

export const blockLog = (): BlockLog => {
    shared ??= clientPlugin<Methods>() as unknown as BlockLog;
    return shared;
};
