export type Page = "Discover" | "My campaigns" | "Receipts" | "Start" | number;
export type Campaign = {
  id: number;
  owner: string;
  title: string;
  goal: number;
  raised: number;
  closed: boolean;
};
export type Receipt = {
  id: number;
  campaign: number;
  title?: string;
  donor: string;
  amount: number;
};
export type State = {
  user: string;
  preview: boolean;
  balance: number | null;
  precision: number;
  campaigns: Campaign[];
  receipts: Receipt[];
};
