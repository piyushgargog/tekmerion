// The shape of a report. It follows the claim record proposed in issue #3, which the team
// hasn't agreed yet: when it is, this is the file to change.
export type Source = {
  id: string;
  name: string;
  short: string;
  about: string;
  url: string;
  retracted?: string; // when it was retracted, if it was
  includes?: string[]; // ids of sources this one already counted
};
export type Claim = { id: string; sourceId: string; quote: string };
export type Line = {
  id: string;
  text: string;
  claimIds: string[]; // the quotes that back the line
  restsOn?: string[]; // ids of lines it depends on
  note?: string;
  repair?: { text: string; claimIds: string[] };
};
export type Report = { question: string; sources: Source[]; claims: Claim[]; lines: Line[] };

export type State = "stands" | "falls" | "check";
export type Verdict = { state: State; changed: boolean; why: string };
