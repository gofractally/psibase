import assert from "node:assert/strict";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

const base = process.env.PSIDE_RESOURCES
  ? pathToFileURL(resolve(process.env.PSIDE_RESOURCES) + "/")
  : new URL("./PsiDE.app/Contents/Resources/", import.meta.url);
const { openGitHubHelp } = await import(new URL("host/github-help.mjs", base));
const request = { action: "githubHelp", destination: "repository", repo: "Example-org/tool.v1" };

test("open only known GitHub pages using the system browser without a shell", async () => {
  const destinations = {
    repository: "https://github.com/Example-org/tool.v1",
    tokens: "https://github.com/settings/personal-access-tokens",
    newToken: "https://github.com/settings/personal-access-tokens/new?name=PsiDE&description=Read+repository+contents+in+PsiDE&target_name=Example-org&contents=read",
    limits: "https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api",
    status: "https://www.githubstatus.com/",
    sso: "https://github.com/orgs/Example-org/sso",
  };
  for (const [destination, url] of Object.entries(destinations)) {
    const calls = [];
    const reply = await openGitHubHelp({ ...request, destination }, (...args) => calls.push(args));
    assert.deepEqual(reply, { ok: true });
    assert.equal(calls.length, 1);
    const [cmd, args, options] = calls[0];
    assert.equal(cmd, "/usr/bin/open");
    assert.deepEqual(args, [url]);
    assert.ok(!options.shell && options.timeout > 0);
  }
});

test("reject URLs, additional request fields, invalid slugs, tokens and unsupported actions", async () => {
  let opened = 0;
  const bad = [
    null, {}, { ...request, action: "other" }, { ...request, url: "https://other.invalid" },
    { ...request, token: "sensitive" }, { ...request, redirect_uri: "https://other.invalid" },
    ...["https://other.invalid", "constructor", "__proto__", null, ["status"]]
      .map(destination => ({ ...request, destination })),
    ...["repository", "newToken", "sso"].map(destination => ({ action: "githubHelp", destination })),
    ...[null, [], {}, 0, "", "github.com/a/b", "https://github.com/a/b", "a/.", "a/..",
      "/b", "a/b/c", "a/b%2F..", "a/b\\c", "-a/b", "a-/b", "a/b?next=evil", "a/b#x",
      "a/b\n", "a/b;echo", "a/ghp_sensitive", "a/GITHUB_PAT_sensitive", "a/gho_sensitive",
      "a".repeat(40) + "/b", "a/" + "b".repeat(101)].map(repo => ({ ...request, repo })),
  ];
  for (const input of bad) {
    await assert.rejects(openGitHubHelp(input, () => opened++), e => !e.message.includes("sensitive"));
  }
  assert.equal(opened, 0);
});

test("redact Launch Services diagnostics on error", async () => {
  await assert.rejects(openGitHubHelp(request, () => { throw Error("sensitive"); }),
    e => /default browser/.test(e.message) && !e.message.includes("sensitive"));
});
