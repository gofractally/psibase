import { reviewFiles } from "./ai-audit.mjs";
import { reviewBatch } from "./audit-project.mjs";
self.onmessage = ({ data }) => self.postMessage("project" in data ? reviewBatch(data.project) : reviewFiles(data));
