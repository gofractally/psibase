export const SUPERVISOR_INITIALIZED = "SUPERVISOR_INITIALIZED" as const;

export interface SupervisorInitialized {
    type: typeof SUPERVISOR_INITIALIZED;
    payload: {};
}

export const isSupervisorInitialized = (
    message: any,
): message is SupervisorInitialized => {
    // TODO add further assertions on expectations in the payload.
    return message && message.type == SUPERVISOR_INITIALIZED;
};

export const buildMessageSupervisorInitialized = (): SupervisorInitialized => ({
    payload: {},
    type: SUPERVISOR_INITIALIZED,
});

/**
 * Asked of the supervisor's frame by a page that did not see it start: a
 * page may put the frame in its HTML so that it loads beside the page's
 * own scripts, before this library is there to hear it say it is ready.
 * The supervisor answers with what it said then (initialized, or that its
 * startup failed); one that has not finished starting says so when it has.
 */
export const SUPERVISOR_PING = "SUPERVISOR_PING" as const;
