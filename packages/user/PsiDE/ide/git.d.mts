// The shared Git engine keeps binary objects immutable and indexes commits
// separately. Heads and refs always contain Git object identifiers.
export type Bytes = Uint8Array<ArrayBuffer>;
export type Tree = Map<string, Bytes>;
export type Sign = (payload: Bytes) => Promise<string>;
export type ObjectKind = "blob" | "tree" | "commit";
export interface GitObject { kind: ObjectKind; bytes: Bytes }
export interface Revision {
  oid: string;
  tree: string;
  parents: string[];
  author: string;
  message: string;
  epoch: number;
}
export interface History {
  branch: string;
  head: string;
  objects: Map<string, GitObject>;
  commits: Map<string, Revision>;
}
export function checkout(repo: Repository, oid?: string): Promise<Tree>;
export function workingTreeId(repo: Repository, files: Tree): Promise<string>;
export interface Repository extends History {
  shallow?: Set<string>;
  userAuthor?: string;
  tree: string;
  branches: Map<string, string>;
  history: Revision[];
  writeID?: string;
}
export type Snapshot = Repository | null | undefined;
export function gitPath(value: string): string;
export function branchName(value: string): string;
export function normalizeRepo(value: Snapshot): Repository | null;
export function switchBranch(repo: Repository, name: string): Repository;
export function createBranch(repo: Repository, name: string, oid?: string): Repository;
export function pointBranch(repo: Repository, name: string, oid: string): Repository;
export function isAncestor(repo: Repository, ancestor: string, descendant?: string): boolean;
export function importGit(previous: Snapshot, incoming: History, localShallow?: Set<string>): Promise<Repository>;
export function checkoutGit(repo: Repository, oid?: string): Promise<{
  files: Tree;
  modes: Map<string, string>;
}>;
export function commit(
  files: Tree, previous: Snapshot, message: string, author?: string, epoch?: number,
  options?: {full?: boolean; modes?: Map<string, string>; allowEmpty?: boolean; sign?: Sign},
): Promise<Repository>;
export function bundle(repo: Repository): Promise<Bytes>;
export function treeId(files: Map<string, Uint8Array>): Promise<string>;
export function ancestors(repo: Repository, oid?: string): Set<string>;
