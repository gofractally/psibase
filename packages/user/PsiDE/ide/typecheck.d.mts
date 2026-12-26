/** Results use UTF-16 offsets. Display line and column are one-based. */
export type SourceFiles = Map<string, Uint8Array>;
export type LanguageCommand = "diagnostics" | "hover" | "definition" | "references" | "completions" | "rename";
export interface LanguageRequest {
  kind: LanguageCommand;
  path: string;
  offset: number;
  newName?: string;
}
export interface LanguageItem {
  path: string;
  offset: number;
  length: number;
  line: number;
  column: number;
  text: string;
  detail?: string;
  kind?: string;
  insertText?: string;
}
export interface LanguageResult {
  ok: boolean;
  items: LanguageItem[];
  message: string;
}
export interface LanguageSession {
  update(path: string, text: string): void;
  query(request: LanguageRequest): Promise<LanguageResult> | LanguageResult;
}
type Build = () => Promise<{ files: SourceFiles }>;
export function languageSession(project: SourceFiles, artifacts?: SourceFiles, build?: Build): Promise<LanguageSession>;
export function checkTypes(project: SourceFiles, artifacts?: SourceFiles, build?: Build): Promise<{
  ok: boolean;
  checked: number;
  count: number;
  message: string;
  version?: string;
  strict?: true;
  interfaces?: string[];
  items?: LanguageItem[];
}>;
export function emitModule(path: string, bytes: Uint8Array): Promise<Uint8Array>;
