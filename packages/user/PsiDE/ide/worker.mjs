let lab;
const previewCache = {};
import { treeId } from "./git.mjs";
import { checkPinned as checkSDK, toolchain } from "./pinned.mjs";
import { fingerprint } from "./files.mjs";
onmessage = async (e) => {
  if (e.data?.reply != null) return; // Dedicated listener handles embedded SDK reads.
  const { seq, files } = e.data;
  try {
    if (e.data.typecheck || e.data.verifyDraft) {
      const { inspectDraft } = await import("./ai-check.mjs");
      const result = await inspectDraft(files, e.data, (line) =>
        postMessage({ seq, line }),
      );
      postMessage({ seq, result });
      return;
    }
    if (e.data.verify) {
      const input = e.data.verify;
      const log = (progress) => postMessage({ progress });
      let bundle = input.files,
        cid;
      if (input.zip) {
        const { unpack } = await import("./archive.mjs");
        bundle = await unpack(input.zip);
      } else if (input.network) {
        const { readStore } = await import("./store-read.mjs");
        ({ files: bundle, cid } = await readStore(
          input.network,
          input.account,
          log,
        ));
      }
      const { verifyBundle, extractSource } = await toolchain(bundle);
      const report = await verifyBundle(bundle, log);
      report.bundle = await fingerprint(bundle);
      if (cid) report.cid = cid;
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
            (msg) => postMessage({ lab: msg }),
            m.plugin,
            m.seed,
            m.services,
          );
        } else if (m.type === "start") lab.start(m.user, m.session);
        else await lab.handle(m);
      } catch (err) {
        postMessage({
          lab: { type: "fault", message: String(err.message || err) },
        });
      }
      return;
    }
    if (e.data.runChain) {
      const { execute } = await import("./sdk/test-chain.mjs");
      postMessage({ chainReport: await execute(e.data.script) });
      return;
    }
    const tree = await treeId(files);
    const sdk = files.has("pside.lock") ? await checkSDK(files) : null;
    if (sdk)
      postMessage({ seq, line: "SDK  " + sdk.slice(0, 12) + " · verified" });
    const { build } = await import("./engine.mjs");
    const { buildWithArtifacts, withSource } = await toolchain(files);
    const output = await buildWithArtifacts(
      files,
      (line) => postMessage({ seq, line }),
      previewCache,
      { sdk, clean: e.data.clean === true, clearCache: e.data.clearCache === true },
    );
    output.files = withSource(files, output.files);
    postMessage({
      seq,
      line: "Source snapshot · " + files.size + " files · included in release",
    });
    if (output.files.has("server/give.wasm") && e.data.runServiceChecks) {
      const { testFunding } = await import("./test-funding.mjs");
      const { checks, refused, balances } = await testFunding(
        output.files,
        (line) => postMessage({ seq, line }),
      );
      output.checkedService = { checks, refused, balances };
    }
    if (output.account === "give" && files.has("tests/adapter.ts")) {
      const { sourceLayout } = await import("./layout.mjs");
      const preview = new Map(files);
      preview.set("ui/adapter.ts", files.get("tests/adapter.ts"));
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
        output.previewError = err.message;
      }
    }
    postMessage({
      seq,
      result: { ...output, tree, sdk, hash: await fingerprint(output.files) },
    });
  } catch (e) {
    postMessage({ seq, error: String(e.message || e) });
  }
};
