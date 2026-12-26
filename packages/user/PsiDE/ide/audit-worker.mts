import { reviewFiles, type AuditInput } from "./ai-audit.mjs";
import { reviewBatch } from "./audit-project.mjs";
self.onmessage = ({data}: MessageEvent<AuditInput | {project: AuditInput}>) =>
  self.postMessage("project" in data ? reviewBatch(data.project) : reviewFiles(data));
