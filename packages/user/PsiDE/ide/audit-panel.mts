import { codingStandards, type AuditTree, type AuditFinding } from "./ai-audit.mjs";
import { auditProject, type ProjectReview } from "./audit-project.mjs";

interface Project {
  key: string;
  name: string;
  files: AuditTree;
}
interface AuditEditor {
  current(): Project | null;
  jump(path: string, line: number): Promise<void>;
  projects?(): Promise<Pick<Project,"key"|"name">[]>;
  select?(key: string): Promise<void>;
}
type Filter = "all" | "blocking" | "warning";

const byId = <T extends HTMLElement = HTMLElement>(id: string) =>
  document.getElementById("audit-" + id) as T;
function el<K extends keyof HTMLElementTagNameMap>(tag: K, text: string, cls = "") {
  const node = document.createElement(tag);
  node.className = cls;
  node.textContent = text;
  return node;
}
function unchanged(source: Project, current: Project | null, path: string) {
  if (!current || source.key !== current.key) return false;
  const check = (p: string) => {
    const a = source.files.get(p), b = current.files.get(p);
    return a === b || (!!a && !!b && a.length === b.length && a.every((byte, i) => byte === b[i]));
  };
  return check("pside.json") && check(path) && current.files.has(path);
}

export function attachAudit(editor: AuditEditor) {
  const dialog = byId<HTMLDialogElement>("center");
  const title = byId("project"), list = byId("list"), status = byId("status");
  const run = byId<HTMLButtonElement>("run"), standards = byId<HTMLButtonElement>("standards");
  const filter = byId("filter"), search = byId<HTMLInputElement>("search");
  const deployed = byId<HTMLInputElement>("deployed"), reasons = byId("reasons");
  const options = filter.querySelectorAll<HTMLButtonElement>("[data-severity]");
  let project: Project | null = null;
  let report: ProjectReview | undefined;
  let controller: AbortController | undefined;
  let mode: Filter = "all";
  let generation = 0;

  const message = (text: string, attention = false) => {
    status.textContent = text;
    status.classList.toggle("au-attention",attention);
  };
  function explain(show: boolean) {
    standards.setAttribute("aria-pressed",String(show));
    standards.textContent = show ? "Back to audit" : "Coding standards";
    reasons.hidden = !show;
    list.hidden = status.hidden = show;
    filter.hidden = show || !report?.count;
    run.hidden = show || !project;
    byId("migration").hidden = show || !project;
    byId("hint").textContent = show ? "These principles also guide the coding assistant." :
      report?.count ? "Select a finding to open that line." : "Checks the current project locally.";
    if (show) reasons.scrollTop = 0;
  }
  reasons.append(el("h3","Coding standards"));
  for (const item of codingStandards) {
    const rule = el("section","");
    rule.append(el("h4",item.title),el("p",item.why));
    reasons.append(rule);
  }
  reasons.append(el("p","Use typed, evolvable PSSZ records first. Reserve PJSON for data that genuinely needs to describe its own structure. A full audit treats all authored code as newly proposed. Agent reviews compare edits with their original source.","au-note"));
  standards.onclick = () => explain(reasons.hidden);
  byId("close").onclick = () => dialog.close();

  async function goTo(item: AuditFinding) {
    try {
      if (!project || !unchanged(project, editor.current(), item.path)) {
        message("The project or file changed. Run the audit again to update the locations.",true);
        return;
      }
      dialog.close();
      await editor.jump(item.path,item.line);
    } catch (err) {
      if (!dialog.open) dialog.showModal();
      message(err instanceof Error ? err.message : "Could not open the file.",true);
    }
  }

  function row(item: AuditFinding) {
    const level = item.severity === "critical" ? "Critical" :
      item.severity === "error" ? "Violation" : "Warning";
    const button = el("button","", "au-finding au-" + item.severity);
    button.type = "button";
    button.dataset.path = item.path;
    button.dataset.line = String(item.line);
    const head = el("span","","au-source");
    head.append(el("span",level,"au-severity"),el("code",item.path+":"+item.line),
      el("span",item.rule,"au-rule"),el("span","↗","au-jump"));
    const reason = el("span","","au-why");
    reason.append(el("b","Why "),item.why);
    button.append(head,el("span",item.message,"au-message"),reason);
    button.onclick = () => void goTo(item);
    return button;
  }
  function render() {
    if (!report) return;
    const {checked, skipped, warnings, blocking, findings, omitted} = report;
    const labels = {all: "All " + (warnings+blocking), blocking: "Violations " + blocking, warning: "Warnings " + warnings};
    for (const button of options) {
      const key = button.dataset.severity as Filter;
      button.setAttribute("aria-pressed",String(mode === key));
      button.textContent = labels[key];
    }
    const query = search.value.trim().toLowerCase();
    const visible = findings.filter(f => (mode === "all" || (mode === "warning") === (f.severity === "warning")) &&
      (!query || [f.path,f.rule,f.message,f.why,f.layer,f.severity].some(v=>v.toLowerCase().includes(query))));
    const counts = checked + (checked === 1 ? " file checked" : " files checked") +
      (skipped ? " · " + skipped + " skipped for privacy or size limits" : "") +
      (omitted ? " · " + omitted + " beyond the detail limit" : "");
    message(counts,!!(skipped || omitted));
    list.replaceChildren();
    list.scrollTop = 0;
    if (!visible.length) {
      const empty = el("div","","au-empty");
      empty.append(el("h3",!checked ? "No eligible source files" : findings.length ? "No matching findings" :
        skipped ? "No findings in the files checked" : "No findings"));
      empty.append(el("p",findings.length ? "Try a different search or severity." : skipped ?
        "Some files could not be reviewed." : "This review checks TypeScript usage and JSON in storage, plugins and services."));
      list.append(empty);
      return;
    }
    let offset = 0;
    const more = el("button","Show more findings","au-more");
    function page() {
      more.remove();
      const rows = visible.slice(offset,offset+75);
      offset += rows.length;
      list.append(...rows.map(row));
      if (offset < visible.length) list.append(more);
    }
    more.onclick = page;
    page();
  }
  search.oninput = render;
  for (const button of options) button.onclick = () => {
    mode = button.dataset.severity as Filter;
    render();
  };

  async function scan() {
    const turn = ++generation;
    controller?.abort();
    const now = new AbortController();
    controller = now;
    const active = () => turn === generation && dialog.open && !now.signal.aborted;
    list.replaceChildren();
    report = undefined;
    project = null;
    title.textContent = "";
    explain(false);
    try {
      project = editor.current();
      if (!project) {
        const projects = await editor.projects?.() ?? [];
        if (!active()) return;
        message(projects.length ? "Choose a project to open and audit." : "Open a project, then choose Audit to check its files.");
        for (const p of projects) {
          const pick = el("button",p.name,"au-project");
          pick.onclick = async () => {
            if (!active()) return;
            list.replaceChildren();
            message("Opening " + p.name + "…");
            try {
              await editor.select?.(p.key);
              if (active()) await scan();
            } catch (error) {
              if (active()) message(error instanceof Error ? error.message : "Cannot open project.",true);
            }
          };
          list.append(pick);
        }
        return;
      }
      title.textContent = project.name;
      explain(false);
      run.disabled = deployed.disabled = true;
      message("Reviewing project source…");
      const result = await auditProject(project.files, {
        signal: now.signal, migrate: deployed.checked,
        progress: n => { if (active()) message(n+" files checked…"); },
      });
      if (!active()) return;
      report = result;
      if (reasons.hidden) explain(false);
      render();
    } catch (error) {
      if (active()) message(error instanceof Error ? error.message : "Unable to check project.",true);
    } finally {
      if (active()) run.disabled = deployed.disabled = false;
    }
  }
  run.onclick = deployed.onchange = () => void scan();
  dialog.onclose = () => {
    ++generation;
    controller?.abort();
    project = null;
    report = undefined;
    list.replaceChildren();
    deployed.checked = false;
  };
  for (const id of ["open-audit","mobile-audit","start-audit"]) {
    const launch = document.getElementById(id);
    if (!launch) continue;
    launch.onclick = () => {
      if (dialog.open) return;
      search.value = "";
      mode = "all";
      deployed.checked = false;
      dialog.showModal();
      void scan();
    };
  }
}
