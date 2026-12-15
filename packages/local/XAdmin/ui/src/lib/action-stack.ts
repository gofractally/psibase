/* eslint-disable @typescript-eslint/no-explicit-any */
interface Action {
    sender: string;
    service: string;
    method: string;
    rawData: string;
}

interface InnerTrace {
    ActionTrace?: ActionTrace;
    ConsoleTrace?: any;
}

interface ActionTrace {
    action: Action;
    rawRetval: string;
    innerTraces: { inner: InnerTrace }[];
    totalTime: number;
    error?: string;
}

/**
 * Which top-level action the node says failed, for a push it refused
 * (status 500: common-lib refusal.ts). None of the three for a
 * failure outside an action.
 */
export interface FailedStep {
    actionIndex?: number;
    service?: string;
    method?: string;
    /** Who refused, where the node said: a service of the chain (its own rule: the same again) or the node itself. */
    cause?: "service" | "node";
}

export interface TransactionTrace {
    actionTraces: ActionTrace[];
    /** Why the transaction is not in a block, in words for a person. */
    error?: string;
    /** As the node sends it: null when there is no error, 0 a service's abort, otherwise the node's cause code. */
    cause?: number | null;
    /** Set for a transaction the node refused: it sends no trace of one. */
    refused?: FailedStep;
}

export const getActionStack = (trace: ActionTrace): Action[] | undefined => {
    if (trace.error) {
        for (const atrace of trace.innerTraces) {
            if (atrace.inner.ActionTrace) {
                const result = getActionStack(atrace.inner.ActionTrace);
                if (result) {
                    return [trace.action, ...result];
                }
            }
        }
        return [trace.action];
    }
};

/**
 * What the boot page shows for a transaction that failed: the step, one
 * line for each action on the way to the failure, then the reason.
 *
 * The steps come from the trace where there is one (a transaction applied
 * in a block and failed there). A transaction the node REFUSED has none:
 * its step is the top-level action the node named.
 */
export const failureLines = (trace: TransactionTrace): string[] => {
    const lines: string[] = [];
    for (const atrace of trace.actionTraces) {
        const stack = getActionStack(atrace);
        if (stack) {
            lines.push(...stack.map((act) => `${act.sender} => ${act.service}::${act.method}`));
            break;
        }
    }
    const step = trace.refused;
    if (lines.length === 0 && step && step.actionIndex !== undefined)
        lines.push(`action ${step.actionIndex + 1}${step.service && step.method ? `: ${step.service}::${step.method}` : ""}`);
    if (trace.error) lines.push(trace.error);
    return lines;
};

/** The trace that stands for a transaction the node refused: no actions ran to show, the words, the action named. */
export const refusedTrace = (step: FailedStep, words: string): TransactionTrace => ({
    actionTraces: [],
    error: words,
    refused: { actionIndex: step.actionIndex, service: step.service, method: step.method, ...(step.cause ? { cause: step.cause } : {}) },
});
