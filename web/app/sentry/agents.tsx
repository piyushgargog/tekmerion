"use client";

import { useEffect } from "react";
import { AGENTS, describe, lastCrossOut, type Agent } from "@/lib/run-view";
import { sampleRun } from "@/lib/sample-run";
import { Icon, Segmented, type IconName } from "./ui";

export type AgentsView = { tab: "live" | "activity" | "agents"; step: number; playing: boolean };
type Props = { view: AgentsView; onView: (next: AgentsView) => void };

const AGENT_ICON: Record<Agent, IconName> = { Planner: "lines", Discovery: "grid", Extractor: "quote", Skeptic: "warn", Writer: "lines", Analyst: "link" };
const JOB: Record<Agent, string> = {
  Planner: "Splits the question", Discovery: "Finds papers", Extractor: "Takes quotes",
  Skeptic: "Checks claims", Writer: "Writes lines", Analyst: "Maps what rests on what",
};
const LAST = sampleRun.length - 1;

// Moves the run on while it is playing.
export function useRunPlayer({ view, onView }: Props) {
  const { step, playing } = view;
  useEffect(() => {
    if (!playing) return;
    const timer = setTimeout(() => onView({ ...view, step: Math.min(step + 1, LAST), playing: step + 1 < LAST }), 1900);
    return () => clearTimeout(timer);
  });
}

export function Monitor({ view, onView }: Props) {
  const { step, playing } = view;
  const moment = describe(sampleRun[step]);
  const who = moment.active.join(" + ") || "Run finished";
  return (
    <>
      <div className="monitor" data-busy={moment.active.length > 0}>
        <span className="radar"><i /><i /><i /><Icon name={moment.active[0] ? AGENT_ICON[moment.active[0]] : "check"} size={28} /></span>
        <b key={who}>{who}</b>
        <small key={step}>{moment.headline}</small>
        <button type="button" className="round" aria-label={playing ? "Pause the run" : "Play the run"} onClick={() => onView({ ...view, playing: !playing, step: !playing && step === LAST ? 0 : step })}>
          <Icon name={playing ? "pause" : "play"} />
        </button>
      </div>
      <div className="scrubber">
        <span>Step {step + 1} of {sampleRun.length}</span>
        <div>
          {sampleRun.map((_, i) => <i key={i} data-past={i <= step} data-now={i === step} />)}
          <input type="range" min={0} max={LAST} value={step} aria-label="Move through the run" onChange={(e) => onView({ ...view, playing: false, step: Number(e.target.value) })} />
        </div>
      </div>
    </>
  );
}

// Shown from the moment a source is crossed out: what fell, and how the plan changed.
export function PlanChange({ step }: { step: number }) {
  const out = lastCrossOut(sampleRun, step);
  if (!out) return null;
  const run = sampleRun[step];
  const number = (id: string) => run.lines.findIndex((l) => l.id === id) + 1;
  return (
    <div className="change" role="status">
      <b><Icon name="warn" size={15} />Source {out.sources.map((s) => `(${s.id}) ${s.title}`).join(", ")} was crossed out</b>
      {out.fallen.map((old) => {
        const now = run.lines.find((l) => l.id === old.id)!;
        const rewritten = now.text !== old.text;
        return (
          <p key={old.id}>
            <s>Line {number(old.id)}: {old.text}</s>
            {rewritten ? <span>New: {now.text}</span> : <small>New plan: search again for this line only, then check, write and link it.</small>}
          </p>
        );
      })}
    </div>
  );
}

export function NowList({ step }: { step: number }) {
  const run = sampleRun[step];
  const { items } = describe(run);
  return (
    <ul className="now" key={step}>
      {items.map((item, i) => <li key={item} className="card" style={{ animationDelay: `${i * 80}ms` }}>{item}</li>)}
      {!items.length && <li className="card">{run.lines.length} lines written, {run.crossed_out.length} source(s) crossed out.</li>}
    </ul>
  );
}

export function ActivityList({ view, onView }: Props) {
  const { step, playing } = view;
  return (
    <div className="events">
      {sampleRun.slice(0, step + 1).map((r, i) => {
        const m = describe(r);
        const current = i === step;
        return (
          <article key={i} className="card event" data-current={current}>
            <button type="button" className="thumb" aria-label={current && playing ? "Pause" : `Play from step ${i + 1}`} onClick={() => onView({ ...view, step: i, playing: current ? !playing : true })}>
              <span><Icon name={current && playing ? "pause" : "play"} size={14} /></span>
            </button>
            <p>
              <span className="who">{m.active.map((a) => <Icon key={a} name={AGENT_ICON[a]} size={15} />)}{m.active.join(", ") || "Done"}</span>
              <small>{m.headline}</small>
              <em>Step {i + 1}</em>
            </p>
            {current && <i className="dot" />}
          </article>
        );
      }).reverse()}
    </div>
  );
}

export function AgentCards({ step }: { step: number }) {
  const { active } = describe(sampleRun[step]);
  return (
    <div className="cards">
      {AGENTS.map((a, i) => {
        const on = active.includes(a);
        return (
          <div key={a} className="card device agent" data-on={on} style={{ animationDelay: `${i * 50}ms` }}>
            <span className="card-title"><Icon name={AGENT_ICON[a]} size={15} />{a}</span>
            <span className="status">{on ? "Working" : "Idle"}</span>
            <span className="card-foot">{JOB[a]}</span>
          </div>
        );
      })}
    </div>
  );
}

export const MockNote = () => <p className="note">Mock run, written by hand. No agent ran.</p>;

// The phone layout: one column, with tabs.
export default function Agents({ view, onView }: Props) {
  const { tab, step } = view;
  useRunPlayer({ view, onView });
  return (
    <>
      <Monitor view={view} onView={onView} />
      <PlanChange step={step} />
      <Segmented
        label="Run details"
        value={tab}
        onChange={(t) => onView({ ...view, tab: t })}
        items={[{ id: "live", label: "Now" }, { id: "activity", label: "Activity", badge: step + 1 }, { id: "agents", label: "Agents" }]}
      />
      <div key={tab} className="panel">
        {tab === "live" && <NowList step={step} />}
        {tab === "activity" && <ActivityList view={view} onView={onView} />}
        {tab === "agents" && <AgentCards step={step} />}
      </div>
      <MockNote />
    </>
  );
}
