export const RUNNER_PAGE = "/runner.html";
export const RUNNER_PORT = "vault-runner-port";

export type RunnerAsked = { runner: "make"; port: MessagePort } | { runner: "drop" };
