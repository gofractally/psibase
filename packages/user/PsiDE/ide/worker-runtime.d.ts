// The SDK supplies this executable module independently of the project.
// Scenarios run against a disposable browser test chain.
declare module "*/sdk/test-chain.mjs" {
  export function execute(script?: string | null): Promise<{
    results: unknown[];
    error?: string;
  }>;
}
