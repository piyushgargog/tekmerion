// Which sources are crossed out, and what crossed them out. A slider may only undo what a slider did.
import type { Report } from "./types.ts";

export type By = "user" | "slider";
export type Crossed = ReadonlyMap<string, By>;

// Crossing out or bringing back one source by name. This always does what it says.
export function toggleSource(crossed: Crossed, id: string) {
  const next = new Map(crossed);
  if (!next.delete(id)) next.set(id, "user");
  return next;
}

export function crossOut(crossed: Crossed, ids: string[]) {
  const next = new Map(crossed);
  ids.forEach((id) => next.set(id, "user"));
  return next;
}

// A slider, dial or power button sets how many of these sources are counted. It moves only the ones the user
// hasn't crossed out by name, so it can never bring one of those back. Retracted sources go first, so turning
// it down drops the weakest proof first.
export function keepSources(report: Report, crossed: Crossed, ids: string[], keep: number) {
  const retracted = (id: string) => Number(!!report.sources.find((s) => s.id === id)!.retracted);
  const free = ids.filter((id) => crossed.get(id) !== "user").sort((a, b) => retracted(b) - retracted(a));
  const next = new Map(crossed);
  free.forEach((id, i) => (i < free.length - keep ? next.set(id, "slider") : next.delete(id)));
  return next;
}
