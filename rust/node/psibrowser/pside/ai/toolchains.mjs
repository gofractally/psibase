// Installed as sdk/toolchains.mjs. The IDE can open source snapshots that
// name either installed compiler. Never retry a rejected verification with
// a different compiler or use module paths obtained from project files.
import * as desktop from "../extended-pinned.mjs";
import * as current from "./current/pinned.mjs";
import * as provenance from "./current/provenance.mjs";
export { recordText } from "./current/provenance.mjs";

const previous = new Set(/* BUNDLED_HASHES */);
const parse = data => JSON.parse(new TextDecoder("utf-8",{fatal:true}).decode(data));
function useDesktop(files) {
  const path = files.has("pside.json") ? "" : "source/";
  const manifest = files.get(path+"pside.json");
  if(!manifest) return false;
  const spec = parse(manifest);
  if (spec.format === "units-v1" || spec.format === "network-v1") return true;
  const lock = files.get(path+"pside.lock");
  return !spec.selfHost && lock && previous.has(parse(lock).sdk);
}
function metadata(files) {
  return useDesktop(files) ? desktop : provenance;
}
export const profile = files => metadata(files).profile(files);
export const record = (files,...args) => metadata(files).record(files,...args);
export const lockFile = files =>
  (useDesktop(files) ? "sdk/" : "sdk/current/sdk/") + profile(files) + ".lock";
export const checkPinned = files => (useDesktop(files) ? desktop : current).checkPinned(files);
export const toolchain = files => (useDesktop(files) ? desktop : current).toolchain(files);
