"use client";

import { useEffect, useId, useState, type PointerEvent } from "react";
import { crossOut, keepSources, toggleSource, type Crossed } from "@/lib/crossed";
import { judge, repairFor, sourcesOf } from "@/lib/judge";
import type { Report, State } from "@/lib/types";
import { lineNumber, NO_REPAIR, sourceById, STATE_ICON, STATE_LABEL } from "./model";
import { Icon, Segmented, Toggle } from "./ui";

export type Mode = "bulb" | "meter" | "curtain";
export const GLOWS = ["#ffd978", "#9df0b8", "#a5e4ff", "#ffb3c6"];
const SWEEP = 300; // degrees of the dial

type Props = {
  report: Report;
  crossed: Crossed;
  line: string;
  onLine: (id: string) => void;
  onChange: (next: Crossed) => void;
  mode: Mode;
  onMode: (mode: Mode) => void;
};

// A lamp that is lit by the proof behind a line.
export function Dial({ share, steps, state, glow, onStep }: { share: number; steps: number; state: State; glow: string; onStep?: (n: number) => void }) {
  const id = useId();
  const angle = -SWEEP / 2 + share * SWEEP;

  function point(e: PointerEvent<SVGSVGElement>) {
    if (!onStep || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const box = e.currentTarget.getBoundingClientRect();
    const deg = (Math.atan2(e.clientX - box.x - box.width / 2, box.y + box.height / 2 - e.clientY) * 180) / Math.PI;
    const f = Math.min(Math.max((deg + SWEEP / 2) / SWEEP, 0), 1);
    const n = Math.round(f * steps);
    if (n !== Math.round(share * steps)) onStep(n);
  }

  return (
    <svg
      className="dial"
      viewBox="0 0 240 240"
      data-state={state}
      data-draggable={!!onStep}
      style={{ ["--glow" as string]: glow }}
      onPointerDown={(e) => {
        if (!onStep) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        point(e);
      }}
      onPointerMove={point}
      role={onStep ? "slider" : "img"}
      tabIndex={onStep ? 0 : undefined}
      aria-label="Sources counted for this line"
      aria-valuemin={onStep ? 0 : undefined}
      aria-valuemax={onStep ? steps : undefined}
      aria-valuenow={onStep ? Math.round(share * steps) : undefined}
      onKeyDown={(e) => {
        const by = e.key === "ArrowRight" || e.key === "ArrowUp" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -1 : 0;
        if (!by || !onStep) return;
        e.preventDefault();
        onStep(Math.min(Math.max(Math.round(share * steps) + by, 0), steps));
      }}
    >
      <defs>
        <radialGradient id={`${id}-pool`} cx="50%" cy="0%" r="100%">
          <stop offset="0" stopColor={glow} stopOpacity=".85" />
          <stop offset="1" stopColor={glow} stopOpacity="0" />
        </radialGradient>
      </defs>

      {Array.from({ length: 24 }, (_, i) => (
        <line key={i} className="tick" x1="120" x2="120" y1="6" y2={i % 6 ? 9 : 18} transform={`rotate(${i * 15} 120 120)`} />
      ))}
      <circle className="ring-rail" cx="120" cy="120" r="92" pathLength="360" strokeDasharray={`${SWEEP} 360`} transform="rotate(120 120 120)" />
      <circle className="ring-value" cx="120" cy="120" r="92" pathLength="360" strokeDasharray={`${share * SWEEP} 360`} transform="rotate(120 120 120)" style={{ opacity: share ? 1 : 0 }} />

      <g className="swing">
        <g className="lamp">
          <path className="pool" d="M88 134 52 190a92 92 0 0 0 136 0l-36-56z" fill={`url(#${id}-pool)`} />
          <line x1="120" y1="40" x2="120" y2="84" className="cord" />
          <rect x="108" y="82" width="24" height="14" rx="3" className="cap" />
          <path d="M108 96h24l24 40H84z" className="shade" />
          <ellipse cx="120" cy="136" rx="36" ry="6" className="rim" />
          <circle cx="120" cy="122" r="9" className="bulb" />
        </g>
      </g>
      <circle cx="120" cy="40" r="3.5" className="pivot" />

      <g className="knob" style={{ transform: `rotate(${angle}deg)` }}>
        <circle cx="120" cy="28" r="10" />
      </g>
    </svg>
  );
}

export function BulbTab({ report, crossed, line, onChange }: Pick<Props, "report" | "crossed" | "line" | "onChange">) {
  const [glow, setGlow] = useState(GLOWS[0]);
  const [demo, setDemo] = useState(false);
  const current = report.lines.find((l) => l.id === line)!;
  const verdict = judge(report, crossed)[line];
  const sources = sourcesOf(report, current.claimIds);
  const left = sources.filter((id) => !crossed.has(id)).length;
  const movable = sources.filter((id) => crossed.get(id) !== "user").length; // what the dial, power and demo can move
  const share = sources.length ? left / sources.length : verdict.state === "stands" ? 1 : verdict.state === "check" ? 0.5 : 0;
  const repair = verdict.state === "falls" ? repairFor(report, current, crossed) : null;
  const running = demo && movable > 0;

  // The demo crosses out one source at a time, then brings back the ones it took.
  useEffect(() => {
    if (!running) return;
    const timer = setTimeout(() => onChange(keepSources(report, crossed, sources, left ? left - 1 : sources.length)), 1400);
    return () => clearTimeout(timer);
  });

  return (
    <>
      <Dial
        share={share}
        steps={sources.length}
        state={verdict.state}
        glow={glow}
        onStep={sources.length ? (n) => onChange(keepSources(report, crossed, sources, n)) : undefined}
      />
      <div className="verdict" data-state={verdict.state} key={`${line}-${verdict.state}`} aria-live="polite">
        <span className="status"><Icon name={STATE_ICON[verdict.state]} size={13} />{STATE_LABEL[verdict.state]}</span>
        <p>{current.text}</p>
        {verdict.why && <small>{verdict.why}</small>}
        {repair && <small className="repair"><b>New line:</b> {repair.text} {sourcesOf(report, repair.claimIds).map((id) => `(${id})`).join(" ")}<em>Rewritten by hand. The agents will do this step.</em></small>}
        {verdict.state === "falls" && !repair && <small className="next-step">{NO_REPAIR}</small>}
      </div>

      <div className="swatches" role="group" aria-label="Lamp colour">
        {GLOWS.map((g) => (
          <button key={g} type="button" aria-label={`Lamp colour ${GLOWS.indexOf(g) + 1}`} aria-pressed={g === glow} style={{ background: g }} onClick={() => setGlow(g)} />
        ))}
      </div>

      {sources.length === 0 ? (
        <p className="note">This line quotes no paper. It rests on {(current.restsOn ?? []).map((id) => `line ${lineNumber(report, id)}`).join(", ")}.</p>
      ) : (
        <>
          <div className="cards quotes">
            {sources.map((id) => {
              const s = sourceById(report, id);
              return (
                <div key={id} className="card device" data-off={crossed.has(id)}>
                  <span className="card-title">{s.short}</span>
                  <Toggle on={!crossed.has(id)} label={`Count ${s.name}`} onChange={() => onChange(toggleSource(crossed, id))} />
                  <span className="card-foot">{s.retracted ? `Retracted ${s.retracted}` : s.about}</span>
                  {current.claimIds.map((c) => report.claims.find((x) => x.id === c)!).filter((c) => c.sourceId === id).map((c) => (
                    <blockquote key={c.id}>“{c.quote}”</blockquote>
                  ))}
                </div>
              );
            })}
          </div>
          <div className="pills">
            <button type="button" className="pill" aria-pressed={running} disabled={!movable} onClick={() => setDemo(!demo)}>
              <span><Icon name="timer" /></span><b>Demo<small>{running ? "Running" : "Off"}</small></b>
            </button>
            <button type="button" className="pill" aria-pressed={left > 0} disabled={!movable} onClick={() => onChange(keepSources(report, crossed, sources, left ? 0 : sources.length))}>
              <span><Icon name="power" /></span><b>Power<small>{left ? "On" : "Off"}</small></b>
            </button>
          </div>
          {movable < sources.length && <p className="note">The dial leaves the sources you crossed out. Switch one on to bring it back.</p>}
        </>
      )}
    </>
  );
}

// The thermostat idea: two big numbers and a tall slider that stress-tests the whole report.
export function MeterTab({ report, crossed, onChange }: Pick<Props, "report" | "crossed" | "onChange">) {
  const ids = report.sources.map((s) => s.id);
  const counted = ids.filter((id) => !crossed.has(id)).length;
  const byName = ids.filter((id) => crossed.get(id) === "user").length;
  const verdicts = judge(report, crossed);
  const standing = report.lines.filter((l) => verdicts[l.id].state === "stands").length;

  return (
    <div className="meter">
      <div className="meter-left">
        <div className="big"><strong key={standing}>{standing}</strong><sup>/{report.lines.length}</sup><span>lines standing</span></div>
        <div className="big"><strong key={counted}>{counted}</strong><sup>/{ids.length}</sup><span>sources counted</span></div>
        <button type="button" className="pill" onClick={() => onChange(crossOut(crossed, report.sources.filter((s) => s.retracted).map((s) => s.id)))}>
          <span><Icon name="cross" /></span><b>Retracted<small>Cross out</small></b>
        </button>
        <button type="button" className="pill" onClick={() => onChange(new Map())}>
          <span><Icon name="check" /></span><b>Reset<small>Count all</small></b>
        </button>
      </div>
      <div className="column">
        <div className="column-rail">
          <i style={{ height: `${(counted / ids.length) * 100}%` }} />
          <b style={{ bottom: `${(counted / ids.length) * 100}%` }} />
          <input
            type="range"
            min={0}
            max={ids.length}
            value={counted}
            aria-label="Sources counted in the whole report"
            onChange={(e) => onChange(keepSources(report, crossed, ids, Number(e.target.value)))}
          />
        </div>
        <ol>{[...ids.keys(), ids.length].reverse().map((n) => <li key={n}>{n}</li>)}</ol>
      </div>
      <ul className="meter-lines">
        {report.lines.map((l, i) => (
          <li key={l.id} data-state={verdicts[l.id].state}>
            <Icon name={STATE_ICON[verdicts[l.id].state]} size={13} />
            Line {i + 1}: {STATE_LABEL[verdicts[l.id].state]}
          </li>
        ))}
      </ul>
      {byName > 0 && <p className="note meter-note">The slider leaves the {byName === 1 ? "source" : `${byName} sources`} you crossed out. Use Reset to count all.</p>}
    </div>
  );
}

// The curtain idea: pull it back to read the proof.
export function CurtainTab({ report, crossed, line }: Pick<Props, "report" | "crossed" | "line">) {
  const [open, setOpen] = useState(100);
  const [auto, setAuto] = useState(false);
  const current = report.lines.find((l) => l.id === line)!;
  const state = judge(report, crossed)[line].state;
  const shown = auto ? (state === "stands" ? 100 : state === "check" ? 50 : 0) : open;
  const set = (n: number) => {
    setAuto(false);
    setOpen(n);
  };
  const quotes = current.claimIds.map((id) => report.claims.find((c) => c.id === id)!);

  return (
    <>
      <div className="window">
        <ul className="proof">
          {quotes.map((q) => (
            <li key={q.id} data-off={crossed.has(q.sourceId)}>
              <mark>“{q.quote}”</mark>
              <small>{sourceById(report, q.sourceId).name}</small>
            </li>
          ))}
          {!quotes.length && <li><small>No quote of its own.</small></li>}
        </ul>
        <span className="rod" />
        <span className="curtain left" style={{ transform: `scaleX(${1 - shown * 0.0088})` }} />
        <span className="curtain right" style={{ transform: `scaleX(${1 - shown * 0.0088})` }} />
      </div>
      <p className="note">Line {lineNumber(report, line)}: {current.text}</p>
      <div className="range">
        <Icon name="moon" />
        <input type="range" min={0} max={100} value={shown} aria-label="Open the curtain" onChange={(e) => set(Number(e.target.value))} />
        <Icon name="sun" />
      </div>
      <div className="pills">
        {[[100, "Open fully"], [50, "Half"], [0, "Closed"]].map(([n, label]) => (
          <button key={label} type="button" className="pill" aria-pressed={!auto && open === n} onClick={() => set(Number(n))}>
            <span><i className="disc" data-fill={n} /></span><b>{label}</b>
          </button>
        ))}
        <button type="button" className="pill" aria-pressed={auto} onClick={() => setAuto(!auto)}>
          <span><Icon name="timer" /></span><b>Auto<small>by verdict</small></b>
        </button>
      </div>
    </>
  );
}

export default function Control(props: Props) {
  const { report, line, onLine, mode, onMode } = props;
  return (
    <>
      <Segmented label="View" value={mode} onChange={onMode} items={[{ id: "bulb", label: "Bulb" }, { id: "meter", label: "Meter" }, { id: "curtain", label: "Curtain" }]} />
      {mode !== "meter" && (
        <div className="chips" role="group" aria-label="Lines">
          {report.lines.map((l, i) => (
            <button key={l.id} type="button" className="chip" aria-pressed={l.id === line} onClick={() => onLine(l.id)}>Line {i + 1}</button>
          ))}
        </div>
      )}
      <div key={mode} className="panel">
        {mode === "bulb" && <BulbTab {...props} />}
        {mode === "meter" && <MeterTab {...props} />}
        {mode === "curtain" && <CurtainTab {...props} />}
      </div>
    </>
  );
}
