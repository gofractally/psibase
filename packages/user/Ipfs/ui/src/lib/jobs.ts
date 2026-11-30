// Reserving a job and following it to its result.
//
// A job is reserved on chain (a transaction, through this app's plugin),
// the provider is told it is waiting, runs it, and posts the result itself.
// Nothing here waits on a connection: the provider is asked how the job is
// doing every so often.

import { getJobs } from "@/hooks/use-home";

import { type Budget, type Job } from "@shared/lib/plugins/ipfs";
import { callPluginFunction, ipfs } from "@shared/lib/plugins";

import { type JobReport, jobReport, takeUp } from "./store";
import { formatRunTime } from "./units";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export interface Progress {
    (line: string): void;
}

export const defaultBudget = (): Budget => ({
    maxRunMs: 120_000n,
    maxGrowth: 256n * 1024n * 1024n,
    maxGas: undefined,
    waitSeconds: 600,
});

/**
 * Reserves `job` with `provider` and waits for the provider's result.
 * Throws if the job did not end by itself with status 0.
 */
export const runJob = async (
    account: string,
    provider: string,
    job: Job,
    say: Progress,
    budget: Budget = defaultBudget(),
): Promise<JobReport & { id: number }> => {
    const before = (await getJobs(account))[0]?.id ?? 0;
    const started = Date.now();
    say("Reserving the job on chain");
    await callPluginFunction(ipfs.api.reserve, [provider, job, budget]);

    // The job's number is given when the transaction is applied.
    let id = 0;
    for (let i = 0; i < 40 && !id; ++i) {
        const newest = (await getJobs(account))[0];
        if (newest && newest.id > before) id = newest.id;
        else await sleep(500);
    }
    if (!id) throw new Error("the reservation did not appear on chain");

    say(`Job ${id}: telling the provider`);
    for (let i = 0; i < 40 && !(await takeUp(id)); ++i) await sleep(500);

    say(`Job ${id}: running`);
    let shown = 0;
    for (;;) {
        const report = await jobReport(id);
        if (report.console.length > shown) shown = report.console.length;
        if (report.state === "failed")
            throw new Error(`job ${id}: ${report.detail || "the provider could not run it"}`);
        if (report.state === "posted" && report.chain !== "waiting") {
            if (report.chain !== "complete")
                throw new Error(
                    `job ${id} ${report.status}${report.detail ? ": " + report.detail : ""}\n${report.console}`,
                );
            // What is billed is the time the command itself ran, as the
            // provider measured it. Waiting for the two transactions (the
            // reservation and the result) is not part of it.
            say(
                `Job ${id}: billed ${formatRunTime(report.runMs)}` +
                    ` (finished ${((Date.now() - started) / 1000).toFixed(1)} s after it was reserved)`,
            );
            return { ...report, id };
        }
        await sleep(500);
    }
};
