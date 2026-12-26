import { codingStandards, type AuditTree } from "./ai-audit.mjs";
import { auditProject } from "./audit-project.mjs";

const usage = `pside audit [DIR] [--json] [--migrate-deployed]
pside audit --standards [--json]

Review the entire project in DIR, defaulting to the current directory.
This reads local source without running it, writing files or using an AI model.
The full review treats existing source as new, including JavaScript.

  --standards          Show the coding standards and reasons without scanning.
  --json               Print one machine-readable report.
  --migrate-deployed   Confirm this project has deployed records to migrate.
                       Omit for development, previews and test chains.
  -h, --help           Show this help.

Exit codes
  0  Complete with no violations. Warnings are allowed.
  1  Violations found.
  2  Incomplete coverage, no checked files or command error.`;

interface Output {
  code: 0 | 1 | 2;
  text: string;
  stderr?: boolean;
}

function formatReport(report: Awaited<ReturnType<typeof auditProject>>): string {
  const { findings, blocking, count, checked, skipped } = report;
  const lines: string[] = [];
  for (const f of findings) {
    lines.push(
      f.path + ":" + f.line + "  " + f.severity + " [" + f.rule + "] " + f.message,
      "  " + f.why,
      "",
    );
  }
  if (count > findings.length)
    lines.push((count - findings.length) + " additional findings beyond the display limit.");
  lines.push(
    checked + " checked · " + skipped + " skipped · " +
    blocking + " violations · " + (count - blocking) + " warnings",
  );
  if (!checked) lines.push("No eligible source files were checked.");
  else if (skipped) lines.push("Partial review. Some inputs exceeded review limits or were excluded for privacy.");
  return lines.join("\n");
}

// Only explicit CLI arguments can set this scan’s migration mode. Neither project metadata nor source
// contents supply arguments. The host provides its existing safe tree reader.
export async function auditCLI(
  args: readonly string[],
  readTree: (directory: string) => Promise<AuditTree>,
): Promise<Output> {
  const end = args.indexOf("--");
  const options = end === -1 ? args : args.slice(0, end);
  const json = options.includes("--json");
  try {
    const paths = options.filter(arg => !arg.startsWith("-"));
    if (end !== -1) paths.push(...args.slice(end + 1));
    for (const arg of options)
      if (arg.startsWith("-") && !["-h", "--help", "--standards", "--json", "--migrate-deployed"].includes(arg))
        throw Error("Unknown audit option " + arg + ". Use pside audit --help.");
    if (options.includes("-h") || options.includes("--help"))
      return { code: 0, text: json ? JSON.stringify({ usage }) : usage };
    const migrate = options.includes("--migrate-deployed");
    if (options.includes("--standards")) {
      if (paths.length || migrate) throw Error("Use pside audit --standards [--json] without a project.");
      const text = json
        ? JSON.stringify({ standards: codingStandards })
        : codingStandards.map(s => s.title + "\n  " + s.why).join("\n\n");
      return { code: 0, text };
    }
    if (paths.length > 1 || paths[0] === "")
      throw Error("Choose one project directory. Use pside audit --help.");
    const files = await readTree(paths[0] ?? ".");
    if (!files.has("pside.json")) throw Error("Choose a project with pside.json in its root.");
    const report = await auditProject(files, { migrate });
    return {
      code: report.skipped || !report.checked ? 2 : report.blocking ? 1 : 0,
      text: json ? JSON.stringify(report) : formatReport(report),
    };
  } catch (error) {
    const message = (error instanceof Error ? error.message : "Audit failed.")
      .replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g, " ").slice(0, 2048);
    return { code: 2, stderr: !json, text: json ? JSON.stringify({ error: message }) : "PsiDE · " + message };
  }
}
