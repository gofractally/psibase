import type { Bytes, ObjectKind, Repository, Snapshot } from "./git.mjs";

export type Access = "read" | "write";
export interface Policy {
  creators: string[];
  requests: {app: string; name?: string; access: Access | "create"}[];
}
export interface Refs {
  name: string;
  write: boolean;
  refs: Record<string, string>;
  grants?: Record<string, Access>;
  bytes: number;
  snapshot?: Snapshot;
}
// The client plugin carries a tagged JSON request. Its response type depends
// on op. Keep the discriminator intact when adapting the transport.
export interface Operations {
  list: [object, string[]];
  create: [{name: string}, Refs];
  refs: [{name: string}, Refs];
  request: [{name: string; access: "create" | Access}, {pending: boolean}];
  grant: [{name: string; app: string; access: Access | "none"}, Refs];
  allowCreate: [{app: string; allow: boolean}, Policy];
  permissions: [object, Policy];
  dismiss: [{app: string}, unknown];
  has: [{name: string; oid: string}, boolean];
  get: [{name: string; oid: string; offset: number}, {kind: ObjectKind; size: number; data: string}];
  put: [{name: string; oid: string; kind: ObjectKind; offset: number; data: string; last: boolean}, {oid?: string}];
  advance: [{name: string; branch: string; oid: string; expected: string | null; path: string[]}, Refs];
}
export type Operation = keyof Operations;
export type Request<K extends Operation = Operation> = {
  [P in K]: {op: P} & Operations[P][0];
}[K];
export type Result<K extends Operation> = Operations[K][1];
export type Call = <K extends Operation>(request: Request<K>) => Promise<Result<K>>;
export function pushGit(call: Call, name: string, repo: Repository, progress?: (n: number)=>void): Promise<Refs>;
export function fetchGit(call: Call, name: string, branch: string, local?: Snapshot, progress?: (n: number)=>void): Promise<Repository>;
export function base64(bytes: Bytes): string;
export function unbase64(encoded: string): Bytes;
