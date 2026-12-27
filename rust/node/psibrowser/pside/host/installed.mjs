// One journal per application on this chain. No data from a connected
// network is used to establish ownership over a pre-existing account.
import { join } from "node:path";
import { readdir, lstat, readFile, writeFile } from "node:fs/promises";
import { isPrimary } from "./deploy.mjs";
import { socketRequest } from "./chain.mjs";

const digest = (x) => typeof x === "string" && /^[a-f0-9]{64}$/.test(x);
async function journal(chain, file) {
  const path = join(chain.data, file);
  const info = await lstat(path);
  if (!info.isFile() || info.uid !== process.getuid() || info.size > 65536 || info.mode & 0o077)
    throw Error("Invalid local record " + file);
  const record = JSON.parse(await readFile(path, "utf8"));
  if (record.chainId !== chain.chainId) throw Error("Wrong chain in " + file);
  return { record, modified: info.mtimeMs };
}
// Early developer previews used the example's name as a file prefix.
// Preserve these journals, including a partially staged installation.
export async function importJournals(chain) {
  const names = new Set(await readdir(chain.data));
  for (const name of names) {
    if (/^(?:deployment|developer|local-resources)-/.test(name)) continue;
    const match =
      /^[a-z][a-z0-9-]*?-(deployment|deskdev|local-resources-[a-z][a-z0-9-]*(?:\+\d+)?)\.json$/.exec(name);
    if (!match) continue;
    const { record } = await journal(chain, name);
    let target;
    if (match[1] === "deskdev" && digest(record.id)) target = "developer-deskdev.json";
    else if (
      match[1] === "deployment" &&
      isPrimary(record.account) &&
      digest(record.bundle) &&
      Array.isArray(record.code) &&
      record.code.every(digest)
    )
      target = "deployment-" + record.account + ".json";
    else if (match[1].startsWith("local-resources-") && Number.isSafeInteger(record.value))
      target = match[1] + ".json";
    if (!target || names.has(target)) continue;
    await writeFile(join(chain.data, target), JSON.stringify(record), { flag: "wx", mode: 0o600 });
    names.add(target);
  }
}
export async function installedApps(chain, onLog = () => {}) {
  const records = [];
  for (const file of await readdir(chain.data)) {
    const match = /^deployment-([a-z][a-z0-9-]*)\.json$/.exec(file);
    if (!match || !isPrimary(match[1])) continue;
    let entry;
    try {
      entry = await journal(chain, file);
    } catch {
      onLog("Skipping unreadable installation record " + file);
      continue;
    }
    const { record, modified } = entry;
    if (record.account === match[1] && record.cid && digest(record.bundle))
      records.push({ ...record, modified });
  }
  const result = [];
  records.sort((a, b) => b.modified - a.modified);
  for (let offset = 0; offset < records.length; offset += 12) {
    const group = records.slice(offset, offset + 12);
    const query = "{" + group.map(({account}, n) =>
      "a" + n + ":resolve(account:" + JSON.stringify(account) + ',folder:"",path:"/site"){handle}'
    ).join(" ") + "}";
    const answer = await socketRequest(chain.socket, "ipfs." + chain.host, "/graphql", { query });
    const { data, errors } = JSON.parse(answer.text);
    if (!data || errors?.length) throw Error("Cannot verify local deployments in Files.");
    // The listing is a hint for the next deploy dialog only. A withdrawal in
    // App Store does not remove a working site. The installer checks again
    // before it changes anything and never infers an opt-in from this hint.
    let cards;
    if (group.some(item => item.listed !== false)) {
      try {
        const listings = "{" + group.map(({account},n) =>
          "a" + n + ":app(account:" + JSON.stringify(account) + "){card{version}}"
        ).join(" ") + "}";
        const reply = await socketRequest(chain.socket, "appstore." + chain.host, "/graphql", {query:listings});
        const result = JSON.parse(reply.text);
        if (!result.errors?.length) cards = result.data;
      } catch { onLog("Cannot refresh listing status. Local sites are still available."); }
    }
    group.forEach(({account, cid, name}, n) => {
      if (data["a" + n]?.handle === cid)
        result.push({account, name:name || account, listed:cards?.["a" + n]?.card?.version === cid});
    });
  }
  return result;
}
