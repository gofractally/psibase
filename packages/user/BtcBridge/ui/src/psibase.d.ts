declare module 'psibase-common' {
 /** Who is signed in and the rounds of signing in (common-lib src/account.ts): what this page uses of it. */
 export const account: {
  readonly current: string|null;
  readonly ready: Promise<string|null|undefined>;
  refresh(): Promise<string|null|undefined>;
  on(event:'change',fn:(account:string|null)=>void): void;
  off(event:'change',fn:(account:string|null)=>void): void;
  signIn(round?:{path?:string}): Promise<void>;
  switchTo(name?:string,round?:{path?:string}): Promise<void>;
  signOut(): Promise<void>;
  manage(round?:{path?:string}): Promise<void>;
 };
 export function getSupervisor(): { functionCall(args:{service:string;plugin?:string;intf:string;method:string;params:unknown[]},options?:{enabled:boolean;returnPath:string}):Promise<any> };
 export function isRedirectErrorObject(error:unknown):boolean;
 export function handlePluginUserPrompt(error:unknown,returnPath:string):void;
 export function siblingUrl(base:string|null|undefined,service:string,path?:string|null):string;
}
