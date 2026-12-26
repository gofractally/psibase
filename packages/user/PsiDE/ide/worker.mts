import type { SourceFiles, LanguageCommand } from "./typecheck.mjs";

// Both the interactive editor and AI checks send structured clone data here.
// A step command reuses a debug session. Only launch receives the source tree.
type DebugCommand = {
  action: "launch" | "continue" | "stepInto" | "stepOver" | "stepOut" |
          "stepBack" | "inspect" | "breakpoints";
  method?: string;
  path?: string;
  user?: string;
  args?: unknown;
  steps?: object[];
  breakpoints?: {path: string; line: number}[];
};
type VerifyInput = {files: SourceFiles} | {zip: Uint8Array} | {network: string; account: string};
type LabCommand =
  | {type: "boot"; plugin: Uint8Array; account: string; services?: Record<string, Uint8Array>; seed?: boolean}
  | ({session: number; seq?: number} & (
    | {type: "snapshot" | "suspend"}
    | {type: "start"; user: string}
    | {type: "decision"; id: string; allow: boolean}
    | {type: "live" | "ledger-query"; id: number; query: Uint8Array}
    | {type: "stop"; id: number}
    | {type: "call"; id: number; method: string; args: object}
  ));
export interface WorkerRequest {
  seq?: number | string;
  reply?: number;
  buildThreads?: number | "auto";
  debug?: DebugCommand;
  files?: SourceFiles;
  typecheck?: boolean;
  intellisense?: {
    kind: LanguageCommand;
    path: string;
    line?: number;
    column?: number;
    offset?: number;
    newName?: string;
  };
  verifyDraft?: boolean;
  artifacts?: SourceFiles;
  verify?: VerifyInput;
  lab?: LabCommand;
  runChain?: boolean;
  compileTests?: {discover?: boolean; artifacts?: SourceFiles};
  script?: string | null;
  clean?: boolean;
  clearCache?: boolean;
  nativePreview?: boolean;
  runServiceChecks?: boolean;
}

type Lab = Awaited<ReturnType<typeof import("./live.mjs").createLab>>;
type DebugSession = Awaited<ReturnType<typeof import("./debug-session.mjs").debugSession>>;
interface BuildOutput {
  files: SourceFiles;
  account?: string;
  preview?: Uint8Array;
  nativeView?: Uint8Array;
  previewError?: string;
  checkedService?: Pick<Awaited<ReturnType<typeof import("./test-funding.mjs").testFunding>>, "checks" | "refused" | "balances" | "efficiency">;
}
function describe(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
function requireSource(files?: SourceFiles): SourceFiles {
  if (!files) throw Error("The worker needs a project snapshot.");
  return files;
}

import { setBuildThreads } from "./build-jobs.mjs";
let lab: Lab | undefined;
let debuggerSession: DebugSession | undefined;
const previewCache = {};
import { treeId } from "./git.mjs";
import { checkPinned as checkSDK, toolchain } from "./pinned.mjs";
import { fingerprint } from "./files.mjs";
onmessage = async (e: MessageEvent<WorkerRequest>) => {
  if (e.data?.reply != null) return; // Dedicated listener handles embedded SDK reads.
  const { seq, files } = e.data;
  if (files || e.data.verify || e.data.buildThreads != null) setBuildThreads(e.data.buildThreads ?? "auto");
  try {
    if (e.data.compileTests) {
      const { compileTests } = await import("./test-compiler.mjs");
      const result = await compileTests(requireSource(files), e.data.compileTests,
        (line?: string) => postMessage({line}));
      postMessage({ result });
      return;
    }
    if (e.data.debug) {
      if (e.data.debug.action === "launch") {
        const { debugSession } = await import("./debug-session.mjs");
        debuggerSession = await debugSession(requireSource(files), e.data.debug, (line?: string) =>
          postMessage({ seq, line }),
        );
      }
      if (!debuggerSession) throw Error("Launch the debugger first.");
      const debug = await debuggerSession.run(e.data.debug);
      postMessage({ seq, debug });
      return;
    }
    if (e.data.typecheck || e.data.verifyDraft || e.data.intellisense !== undefined) {
      const { inspectDraft } = await import("./ai-check.mjs");
      const result = await inspectDraft(requireSource(files), {
        typecheck: e.data.typecheck, verifyDraft: e.data.verifyDraft,
        intellisense: e.data.intellisense, artifacts: e.data.artifacts,
      }, (line?: string) =>
        postMessage({ seq, line }),
      );
      postMessage({ seq, result });
      return;
    }
    if (e.data.verify) {
      const input = e.data.verify;
      const log = (progress?: string) => postMessage({ progress });
      let bundle: SourceFiles, cid: string | undefined;
      if ("zip" in input) {
        const { unpack } = await import("./archive.mjs");
        bundle = await unpack(input.zip);
      } else if ("network" in input) {
        const { readStore } = await import("./store-read.mjs");
        ({ files: bundle, cid } = await readStore(
          input.network,
          input.account,
          log,
        ));
      } else bundle = input.files;
      const { verifyBundle, extractSource } = await toolchain();
      const report = {
        ...await verifyBundle(bundle, log),
        bundle: await fingerprint(bundle),
        ...(cid && {cid}),
      };
      const source = report.source ? extractSource(bundle) : null;
      postMessage({ report, source });
      return;
    }
    if (e.data.lab) {
      const m = e.data.lab;
      try {
        if (m.type === "boot") {
          const { createLab } = await import("./live.mjs");
          lab = await createLab(
            (msg: unknown) => postMessage({ lab: msg }),
            m.plugin,
            m.seed,
            m.services,
            m.account,
          );
        } else {
          if (!lab) throw Error("Start the test chain first.");
          let ok: boolean | undefined = true;
          if (m.type === "start") lab.start(m.user, m.session);
          else if (m.type !== "snapshot") ok = await lab.handle(m);
          if (m.seq)
            postMessage({
              lab: {
                type: "ack",
                seq: m.seq,
                session: m.session,
                ok,
                ...lab.snapshot(),
              },
            });
        }
      } catch (err) {
        postMessage({
          lab: { type: "fault", message: describe(err) },
        });
      }
      return;
    }
    if (e.data.runChain) {
      const { execute } = await import("./sdk/test-chain.mjs");
      postMessage({ chainReport: await execute(e.data.script) });
      return;
    }
    if (!files) throw Error("Build requires a source tree.");
    const tree = await treeId(files);
    const sdk = files.has("pside.lock") ? await checkSDK(files) : null;
    if (sdk)
      postMessage({ seq, line: "SDK  " + sdk.slice(0, 12) + " · verified" });
    const { build } = await import("./engine.mjs");
    const { buildWithArtifacts, withSource } = await toolchain();
    const output: BuildOutput = await buildWithArtifacts(
      files,
      (line?: string) => postMessage({ seq, line }),
      previewCache,
      {
        sdk,
        clean: e.data.clean === true,
        clearCache: e.data.clearCache === true,
      },
    );
    output.files = withSource(files, output.files);
    postMessage({
      seq,
      line: "Source snapshot · " + files.size + " files · included in release",
    });
    const profile =
      files.has("pside.json") &&
      JSON.parse(new TextDecoder().decode(files.get("pside.json"))).cargo;
    if (
      (e.data.nativePreview || profile === "service-v1" || (profile === "funding-v1" && files.has("tests/home.json"))) &&
      profile &&
      output.account !== "tickets"
    ) {
      const { nativeView } = await import("./preview-build.mjs");
      const view = new Map(files);
      for (const [path, data] of output.files)
        if (path.startsWith("schema/")) view.set(path, data);
      // A transport that the simulator does not support must not change
      // whether the release itself builds or verifies.
      try {
        output.nativeView = await nativeView(view, build);
      } catch (err) {
        output.previewError = describe(err);
      }
    }
    if (
      profile === "funding-v1" &&
      output.files.has("server/give.wasm") &&
      e.data.runServiceChecks
    ) {
      const { testFunding } = await import("./test-funding.mjs");
      const { checks, refused, balances, efficiency } = await testFunding(
        output.files,
        (line?: string) => postMessage({ seq, line }),
      );
      output.checkedService = { checks, refused, balances, efficiency };
    }
    if (
      !e.data.nativePreview &&
      profile === "funding-v1" &&
      output.account === "give" &&
      files.has("tests/adapter.ts")
    ) {
      const { sourceLayout } = await import("./layout.mjs");
      const preview = new Map(files);
      const adapter = files.get("tests/adapter.ts");
      if (!adapter) throw Error("Missing test adapter.");
      preview.set("ui/adapter.ts", adapter);
      const settings = JSON.parse(
        new TextDecoder().decode(files.get("pside.json")),
      );
      preview.set(
        "pside.json",
        new TextEncoder().encode(
          JSON.stringify({ name: settings.name, entry: settings.entry }),
        ),
      );
      output.preview = (await build(sourceLayout(preview))).files.get(
        "site/app.js",
      );
    }
    if (output.account === "tickets") {
      const { localView } = await import("./preview-build.mjs");
      try {
        const view = new Map(files);
        for (const [path, data] of output.files)
          if (path.startsWith("schema/")) view.set(path, data);
        output.preview = await localView(view, build);
      } catch (err) {
        output.previewError = describe(err);
      }
    }
    postMessage({
      seq,
      result: { ...output, tree, sdk, hash: await fingerprint(output.files) },
    });
  } catch (e) {
    postMessage({ seq, error: describe(e) });
  }
};
