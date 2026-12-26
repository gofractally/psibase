// Save one reviewed change on the selected branch. The picker supplies
// additions and replacements only. Restoring is an explicit whole-tree action.
import { checkoutGit, commit, gitPath, normalizeRepo } from "./git.mjs";
import { pushGit } from "./git-exchange.mjs";
import { safePath } from "./files.mjs";

const MiB = 1024 * 1024;
const sizeError =
  "Choose a smaller version. Git supports 500 project files, 8 MiB per file and 32 MiB in total.";
const stale =
  "This branch changed while you were working. Refresh and review the latest version before saving.";

// Catch common accidental imports. These checks cannot recognize every secret.
// Never include a suspect path or content in an error or send it to a signer.
const sensitivePath =
  /(?:^|\/)(?:\.env(?:\..*)?|\.(?:npmrc|netrc|pypirc|git-credentials|ssh|aws|gnupg)|id_(?:rsa|dsa|ecdsa|ed25519)|(?:secrets?|credentials?|private[-_]?key|service[-_]?account)(?:[._-][^/]*)?|[^/]+\.(?:pem|key|p12|pfx|jks|keystore|kdbx|jwk))(?:\/|$)/i;
const sensitiveText =
  /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----|\b(?:github_pat_[a-z0-9_]{12,}|gh[pousr]_[a-z0-9]{22,}|glpat-[a-z0-9_-]{12,}|sk-[a-z0-9_-]{20,}|(?:AKIA|ASIA)[A-Z0-9]{16}|(?:Bearer|Basic)\s+[a-z0-9._+/=-]{16,})|(?:https?|git|ssh|postgres(?:ql)?|mysql|mongodb):\/\/[^\s/:@]+:[^\s/@]+@|(?:password|passphrase|private[_-]?key|secret|api[_-]?key|(?:access|auth|refresh)[_-]?token)["']?\s*[:=]\s*["'][^"'\r\n]{8,}["']/i;
const secretError =
  "Possible credentials found. Remove private keys, tokens and secret files before saving.";

function selectedFiles(input) {
  if (!(input instanceof Map) || !input.size)
    throw Error("Choose one or more files to save.");
  if (input.size > 500) throw Error(sizeError);
  const files = new Map();
  let total = 0;
  for (const [path, bytes] of input) {
    if (typeof path !== "string" || path.length > 512)
      throw Error("Choose a valid file path.");
    if (sensitivePath.test(path) || sensitiveText.test(path))
      throw Error(secretError);
    gitPath(path);
    if (!(bytes instanceof Uint8Array))
      throw Error("Read each selected file as bytes before saving.");
    if (bytes.length > 8 * MiB || (total += bytes.length) > 32 * MiB)
      throw Error(sizeError);
    const copy = new Uint8Array(bytes);
    if (sensitiveText.test(new TextDecoder().decode(copy)))
      throw Error(secretError);
    files.set(path, copy);
  }
  return files;
}

// Match the shared engine's remote checkout limits, including existing files
// and Git-only paths such as .github that aren't in the editor's project.
function checkTree(files) {
  const entries = new Set();
  let total = 0,
    visible = 0;
  for (const [path, bytes] of files) {
    if (bytes.length > 8 * MiB || (total += bytes.length) > 32 * MiB)
      throw Error(sizeError);
    const parts = path.split("/");
    if (parts.length > 12) throw Error("Use at most 12 levels in file paths.");
    let prefix = "";
    for (const part of parts) {
      prefix += "/" + part;
      entries.add(prefix);
    }
    if (entries.size > 4096)
      throw Error("Too many files and folders for a Git checkout.");
    try {
      safePath(path);
    } catch {
      continue;
    }
    if (++visible > 500) throw Error(sizeError);
  }
}

export async function saveVersion({
  call,
  name,
  repo,
  author,
  message,
  files,
  restore,
  sign,
  persist,
}) {
  const base = normalizeRepo(repo);
  const branch = base?.branch ?? "main";
  const expected = base?.head ?? null;
  const restoring = restore != null;
  if (restoring && files != null)
    throw Error(
      "Choose either files to save or an earlier version to restore.",
    );
  if (restoring && !base?.history.some((entry) => entry.oid === restore))
    throw Error("Choose an earlier version of this branch.");
  if (typeof message !== "string" || !message.trim() || message.length > 4096)
    throw Error("Describe this version in 1 to 4096 characters.");
  if (sensitiveText.test(message) || sensitiveText.test(author))
    throw Error(secretError);
  // Freeze the picker bytes before the first await, including during Vault review.
  const changes = restoring ? [] : selectedFiles(files);
  const transport = async (request) => {
    const result = await call(request);
    if (request.op === "refs") {
      if (!result?.write)
        throw Error("Ask for write access to this repository in Git.");
      const current = Object.hasOwn(result.refs, branch)
        ? result.refs[branch]
        : null;
      if (current !== expected || (!base && Object.keys(result.refs).length))
        throw Error(stale);
    }
    return result;
  };
  // Check once before signing, then again in pushGit after the signature.
  // Its final advance includes this exact expected head for atomic comparison.
  await transport({ op: "refs", name });
  const tree = base
    ? await checkoutGit(base, restore ?? expected)
    : { files: new Map(), modes: new Map() };
  for (const [path, bytes] of changes) tree.files.set(path, bytes);
  checkTree(tree.files);
  if (restoring && base.commits.get(restore).tree === base.tree)
    throw Error("This branch already has the selected version.");
  const next = await commit(tree.files, base, message, author, undefined, {
    full: true,
    modes: tree.modes,
    // Git also permits an earlier snapshot with no files.
    allowEmpty: restoring && tree.files.size === 0,
    sign: sign ?? undefined,
  });
  let total = 0;
  for (const { bytes } of next.objects.values())
    if ((total += bytes.length) > 96 * MiB || next.objects.size > 30000)
      throw Error("The history would exceed the Git workspace limit.");
  if (persist) return persist(next);
  const saved = await pushGit(transport, name, next);
  if (saved?.refs?.[branch] !== next.head)
    throw Error("Git did not confirm this version. Refresh before retrying.");
  return next;
}
