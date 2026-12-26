// Host-side driver for the editor's separate "Test UI" action. It gets a
// fresh, loopback-only browser context. No deployment bridge is present.
import { decodeChecks } from "./prompt.mjs";

export interface PreviewPage {
  goto(url: string): Promise<unknown>;
  evaluate<T, A>(fn: (arg: A) => T, arg: A): Promise<T>;
  waitForFunction(fn: () => boolean, arg?: undefined, options?: { timeout: number }): Promise<unknown>;
  click(selector: string, options?: { timeout: number }): Promise<unknown>;
  innerText(selector: string): Promise<string>;
}

function base64(bytes: Uint8Array) {
  let text = "";
  for (let i = 0; i < bytes.length; i += 8192)
    text += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(text);
}

export async function runPreview(
  page: PreviewPage, origin: string, files: ReadonlyMap<string, Uint8Array>,
) {
  // Select exactly the script that present() will offer in the editor.
  const input = (name: string) => {
    if (!files.has(name)) throw Error("Missing " + name);
    return JSON.parse(new TextDecoder().decode(files.get(name)));
  };
  const settings = input("pside.json");
  const app = input(files.has("psibase.json") ? "psibase.json" : "release/psibase.json");
  const home = settings.cargo === "service-v1" || app.account === "tickets";
  const name = home ? "home.json" : "ui.json";
  const script = ["tests/" + name, "test/" + name].find(path => files.has(path));
  if (!script) throw Error("The editor requires tests/" + name + " for this project.");
  const checks = home ? input(script) : decodeChecks(files.get(script)!);
  if (!Array.isArray(checks) || !checks.length || checks.length > 128)
    throw Error("Use 1–128 Home UI steps.");
  if ([...files.values()].reduce((size, b) => size + b.length, 0) > 33554432)
    throw Error("Project exceeds the editor's 32 MiB limit.");

  const result = { script, steps: checks.length, ok: false, summary: "", receipts: [] as string[] };
  if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(origin)) throw Error("Expected a local PsiDE origin.");
  await page.goto(origin);
  await page.waitForFunction(() => {
    const input = document.querySelector<HTMLInputElement>("#directory");
    const start = document.getElementById("workspace-start");
    return !!input?.onchange && (start ? !start.hidden : document.title.endsWith(" · PsiDE"));
  });

  // Feed the exact in-memory snapshot to the folder importer. Never re-read
  // the user's directory, pass on special files or mount it on the server.
  await page.evaluate((entries: [string, string][]) => {
    const input = document.querySelector<HTMLInputElement>("#directory")!;
    const files = entries.map(([path, data]) => {
      const file = new File([Uint8Array.from(atob(data), c => c.charCodeAt(0))], path.split("/").pop()!);
      return Object.defineProperty(file, "webkitRelativePath", { value: "preview/" + path });
    });
    Object.defineProperty(input, "files", { configurable: true, value: files });
    try {
      input.dispatchEvent(new Event("change"));
    } finally {
      Reflect.deleteProperty(input, "files");
    }
  }, Array.from(files, ([path, bytes]): [string, string] => [path, base64(bytes)]));
  await page.waitForFunction(() =>
    !!document.querySelector('#project option[value^="user-"]:checked'));
  await page.click("#build");
  await page.waitForFunction(() =>
    !!document.querySelector("#state.ok, #state.error"), undefined, { timeout: 900000 });

  const built = await page.evaluate(() =>
    !!document.querySelector("#state.ok") && !!document.querySelector("#ui-test:not([hidden])"), undefined);
  if (!built) {
    const detail = (await page.innerText("#log")).trim().slice(-400);
    throw Error("Build failed or UI preview unavailable. " + detail);
  }
  if (!home) {
    await page.click("#ui-test");
    await page.waitForFunction(() =>
      !!document.getElementById("stats")?.textContent?.startsWith("UI test · "), undefined, { timeout: 12000 });
    result.summary = await page.innerText("#stats");
    result.ok = result.summary === "UI test · " + checks.length + " checks passed";
    return result;
  }

  // A "Starting…" message is expected while the isolated chain boots.
  await page.waitForFunction(() =>
    !!document.querySelector("iframe.test-frame") ||
    /stopped|unavailable/i.test(document.querySelector("#frame .message strong")?.textContent ?? ""),
    undefined, { timeout: 35000 });
  if (!await page.evaluate(() => !!document.querySelector("iframe.test-frame"), undefined))
    throw Error(await page.innerText("#frame"));
  await page.click("#ui-test");
  // Only the exact test prompt in the editor can start the simulated Home
  // scenario. Approvals inside the scenario are handled by playground.mjs.
  const approved = await page.evaluate((count: number) => {
    const prompt = document.querySelector<HTMLDialogElement>("dialog.sim-modal[open]");
    if (!prompt?.textContent?.includes("Run " + count + " UI steps?")) return false;
    const button = [...prompt.querySelectorAll("button")].find(b => b.textContent === "Run UI test");
    button?.click();
    return !!button;
  }, checks.length);
  if (!approved) throw Error("The editor did not offer the local Home UI scenario.");
  await page.waitForFunction(() =>
    /^(UI test passed ·|Timed out at |Stopped$|Unknown test account\.)/.test(
      document.getElementById("lab-status-line")?.textContent ?? ""
    ), undefined, { timeout: 30000 + 16000 * checks.length });
  result.summary = await page.innerText("#lab-status-line");
  if (result.summary === "Stopped") result.summary += " · " + (await page.innerText("#frame")).slice(-320);
  result.receipts = (await page.innerText("#log")).split("\n").filter(line => /^#\d+ @/.test(line));
  result.ok = new RegExp("^UI test passed · " + checks.length + " steps · #\\d+$").test(result.summary);
  return result;
}
