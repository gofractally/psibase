export function homeShell(options:{
  frame: HTMLIFrameElement;
  icon?: string;
  account: string;
  name: string;
  user?: string;
  choose?: () => void;
  browse?: () => void;
}): HTMLElement;
