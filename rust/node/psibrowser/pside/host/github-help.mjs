// Invoked by the trusted editor through the session-bound /desktop handler.
// Only the destination key and owner/repository can come from the editor.
import { execFile } from "node:child_process";
import { promisify } from "node:util";

const run = promisify(execFile);
const invalid = () => Error("Choose a supported GitHub help page.");
const slug = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?\/[A-Za-z0-9_.-]{1,100}$/;

function helpURL(request) {
  if (request?.action !== "githubHelp" ||
      Object.keys(request).some(key => !["action", "destination", "repo"].includes(key)))
    throw invalid();
  const { destination, repo } = request;
  if (repo !== undefined &&
      (typeof repo !== "string" || !slug.test(repo) ||
       /\/\.{1,2}$|github_pat_|gh[pousr]_/i.test(repo)))
    throw Error("Use a GitHub repository name in owner/repository format.");
  switch (destination) {
    case "tokens":
      return "https://github.com/settings/personal-access-tokens";
    case "limits":
      return "https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api";
    case "status":
      return "https://www.githubstatus.com/";
  }
  if (!repo) throw invalid();
  const owner = repo.split("/")[0];
  switch (destination) {
    case "repository":
      return "https://github.com/" + repo;
    case "newToken": {
      // GitHub still asks the user to select repositories and approve access.
      const query = new URLSearchParams({
        name: "PsiDE",
        description: "Read repository contents in PsiDE",
        target_name: owner,
        contents: "read",
      });
      return "https://github.com/settings/personal-access-tokens/new?" + query;
    }
    case "sso":
      return "https://github.com/orgs/" + owner + "/sso";
    default:
      throw invalid();
  }
}

export async function openGitHubHelp(request, execute = run) {
  const url = helpURL(request);
  try {
    await execute("/usr/bin/open", [url], { timeout: 10000, maxBuffer: 16384 });
  } catch {
    throw Error("Could not open the GitHub page in your default browser.");
  }
  return { ok: true };
}
