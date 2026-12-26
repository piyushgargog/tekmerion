"use client";

import { Dial, GLOWS } from "./control";
import { lineNumber, sourceById, STATE_ICON } from "./model";
import { Icon } from "./ui";
import type { Sentry } from "./use-sentry";

const OUTCOMES = [
  { state: "stands", text: "A line with another independent source stays." },
  { state: "falls", text: "A line that lost its only source falls." },
  { state: "check", text: "A line resting on a fallen one is checked again." },
] as const;

// Where a visitor lands: what Tekmerion is, one line of the report as a lamp, and the move that puts it out.
export default function Welcome({ app, onStart, onAgents }: { app: Sentry; onStart: () => void; onAgents: () => void }) {
  const { report, crossed, verdicts, toggle } = app;
  const line = report.lines[1];
  const source = sourceById(report, report.claims.find((c) => c.id === line.claimIds[0])!.sourceId);
  const off = crossed.has(source.id);
  const state = verdicts[line.id].state;
  const out = state === "falls";

  return (
    <div className="welcome">
      <div className="welcome-lamp">
        <Dial share={out ? 0 : 1} steps={1} state={state} glow={GLOWS[0]} />
        <p className="welcome-line" data-out={out} aria-live="polite">
          <b>Line {lineNumber(report, line.id)}</b> <span>{line.text}</span>
          <small key={String(off)}>
            {out ? `It fell: ${verdicts[line.id].why.toLowerCase()}.` : `Lit by (${source.id}) ${source.name}, retracted ${source.retracted}.`}
          </small>
        </p>
      </div>
      <div className="welcome-text">
        <span className="eyebrow">Greek for “proof”</span>
        <h1>Tekmerion</h1>
        <p className="about">A research assistant for people writing literature reviews. It remembers which source every key line rests on, so when a paper is retracted you can see what falls.</p>
        <h2 className="tagline">
          {["Cross out a source.", "See what falls."].map((part, i) => <span key={part} style={{ animationDelay: `${0.35 + i * 0.25}s` }}>{part} </span>)}
        </h2>
        <ul className="outcomes">
          {OUTCOMES.map((o, i) => (
            <li key={o.state} data-state={o.state} style={{ animationDelay: `${0.7 + i * 0.12}s` }}>
              <Icon name={STATE_ICON[o.state]} size={14} />
              <span>{o.text}</span>
            </li>
          ))}
        </ul>
        <button type="button" className="try" data-off={off} onClick={() => toggle(source.id)}>
          <span><Icon name={off ? "check" : "cross"} /></span>
          {off ? "Bring the source back" : "Cross out the retracted source"}
        </button>
        <div className="welcome-actions">
          <button type="button" className="primary" onClick={onStart}>Start testing</button>
          <button type="button" className="ghost" onClick={onAgents}>See the agents work</button>
        </div>
        <small>This demo runs on a sample report written by hand from real papers. The agents are not connected yet.</small>
      </div>
    </div>
  );
}
