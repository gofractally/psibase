import { clientPlugin } from "/common/common-lib.js";
import { appleRelease } from "./apple-release.js";

clientPlugin();
const byId = (id) => document.getElementById(id);
const platform = byId("platform");
const os = navigator.userAgentData?.platform || navigator.platform;
platform.value = /^Win/i.test(os) ? "windows" : /^Mac/i.test(os) ? "mac" : "linux";

function supervisorOrigin(location) {
  const labels = location.hostname.split(".");
  if (
    location.protocol !== "https:" ||
    location.username || location.password ||
    labels.shift() !== "ai" || !labels.length ||
    !labels.every((part) => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(part))
  ) return null;
  // Only a validated DNS name and the HTTPS URL's numeric port enter a command.
  const url = new URL(location.origin);
  url.hostname = "supervisor." + labels.join(".");
  return url.origin;
}

const origin = supervisorOrigin(new URL(location.href));
function setupOllama() {
  const system = platform.value;
  byId("ollama-download").href = "https://ollama.com/download/" + system;
  byId("terminal").textContent = system === "windows" ? "PowerShell" : "Terminal";
  byId("permissions").hidden = !origin;
  byId("invalid-origin").hidden = !!origin;
  byId("connect-ollama").hidden = !origin;
  if (!origin) return;
  byId("supervisor-origin").textContent = origin;
  const steps = {
    mac: [
      "Quit Ollama from the menu bar. Run this in Terminal.",
      'launchctl setenv OLLAMA_ORIGINS "' + origin + '"',
      "Reopen Ollama. Repeat after signing out of macOS.",
    ],
    windows: [
      "Quit Ollama from the system tray. Run this in PowerShell.",
      '[Environment]::SetEnvironmentVariable("OLLAMA_ORIGINS", "' + origin + '", "User")',
      "Reopen Ollama from the Start menu.",
    ],
    linux: [
      "For a systemd install, run sudo systemctl edit ollama.service and add these lines above the comment.",
      '[Service]\nEnvironment="OLLAMA_ORIGINS=' + origin + '"',
      "Save, exit and run sudo systemctl restart ollama.service.",
    ],
  };
  const [before, command, after] = steps[system];
  byId("before-command").textContent = before;
  byId("ollama-command").textContent = command;
  byId("after-command").textContent = after;
}

if (appleRelease) {
  const download = document.createElement("a");
  download.href = "./Psibase-AI-macOS.zip";
  download.download = "Psibase-AI-macOS.zip";
  download.textContent = "Download Psibase AI";
  byId("apple-release").replaceChildren(download, ", unzip it, move it to Applications and open it once.");
}

const methods = ["lmstudio", "ollama", "apple"];
function choose(method) {
  if (platform.value !== "mac" && method === "apple") method = "lmstudio";
  for (const id of methods) {
    byId("method-" + id).setAttribute("aria-pressed", String(id === method));
    byId(id).hidden = id !== method;
  }
  byId("server-help").hidden = byId("server-guides").hidden = method === "apple";
  byId("copy-status").textContent = "";
  byId("help").open = false;
}
function changePlatform() {
  byId("method-apple").hidden = platform.value !== "mac";
  setupOllama();
  choose(methods.find((id) => !byId(id).hidden));
}
for (const id of methods) byId("method-" + id).onclick = () => choose(id);
byId("switch-ollama").onclick = () => {
  choose("ollama");
  byId("method-ollama").focus();
};
platform.onchange = changePlatform;
changePlatform();

for (const button of document.querySelectorAll("[data-copy]")) {
  button.onclick = async () => {
    const code = byId(button.dataset.copy);
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
      setTimeout(() => { button.textContent = "Copy"; }, 1600);
    } catch {
      // Some Home web views do not grant clipboard access.
      const range = document.createRange();
      range.selectNodeContents(code);
      const selected = window.getSelection();
      selected.removeAllRanges();
      selected.addRange(range);
      byId("copy-status").textContent = "Text selected. Use your device’s Copy command.";
    }
  };
}
