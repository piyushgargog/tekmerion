"use client";

import { useRef } from "react";
import type { Crossed } from "@/lib/crossed";
import { judge, sourcesOf } from "@/lib/judge";
import type { Report } from "@/lib/types";
import { lineNumber, linesUsing, sourceById, STATE_ICON, STATE_LABEL } from "./model";
import { Icon, SlideAction } from "./ui";

export function Paper({ report, sourceId, crossed }: { report: Report; sourceId: string; crossed: boolean }) {
  const source = sourceById(report, sourceId);
  const quote = report.claims.find((c) => c.sourceId === sourceId)!.quote;
  return (
    <div className="paper" data-off={crossed}>
      <div className="paper-sheet">
        <strong>{source.name}</strong>
        <small>{source.about}</small>
        <i /><i /><i />
        <mark>“{quote}”</mark>
        <i /><i />
      </div>
      <span className="scan" />
      <span className="stamp">{crossed ? "Crossed out" : source.retracted ? "Retracted" : ""}</span>
    </div>
  );
}

export function LineCards({ report, crossed, onLine, current }: {
  report: Report;
  crossed: Crossed;
  onLine: (id: string) => void;
  current?: string;
}) {
  const verdicts = judge(report, crossed);
  return (
    <div className="cards">
      {report.lines.map((line, i) => {
        const v = verdicts[line.id];
        const all = sourcesOf(report, line.claimIds);
        const left = all.filter((id) => !crossed.has(id)).length;
        const share = all.length ? left / all.length : v.state === "stands" ? 1 : v.state === "check" ? 0.5 : 0;
        return (
          <button key={line.id} type="button" className="card line-card" data-state={v.state} aria-current={current === line.id || undefined} style={{ animationDelay: `${i * 60}ms` }} onClick={() => onLine(line.id)}>
            <span className="card-title">Line {lineNumber(report, line.id)}</span>
            <span className="status" key={v.state}><Icon name={STATE_ICON[v.state]} size={12} />{STATE_LABEL[v.state]}</span>
            <span className="card-text">{line.text}</span>
            <svg className="arc" viewBox="0 0 100 56" aria-hidden="true">
              <path d="M8 52a42 42 0 0 1 84 0" pathLength="100" className="arc-rail" />
              <path d="M8 52a42 42 0 0 1 84 0" pathLength="100" className="arc-value" strokeDasharray="100" strokeDashoffset={100 - share * 100} />
            </svg>
            <span className="card-foot">{all.length ? `Sources ${all.map((id) => `(${id})`).join(" ")}: ${left} of ${all.length} counted` : "Rests on another line"}</span>
          </button>
        );
      })}
    </div>
  );
}

export default function Home({ report, crossed, source, onSource, onToggle, onLine, onLive }: {
  report: Report;
  crossed: Crossed;
  source: string;
  onSource: (id: string) => void;
  onToggle: (id: string) => void;
  onLine: (id: string) => void;
  onLive: (id: string) => void;
}) {
  const at = report.sources.findIndex((s) => s.id === source);
  const swipe = useRef<number | null>(null);
  const go = (i: number) => onSource(report.sources[Math.min(Math.max(i, 0), report.sources.length - 1)].id);

  return (
    <>
      <div className="chips" role="group" aria-label="Sources">
        {report.sources.map((s) => (
          <button key={s.id} type="button" className="chip" aria-pressed={s.id === source} data-off={crossed.has(s.id)} onClick={() => onSource(s.id)}>
            {s.short}
          </button>
        ))}
      </div>

      <div
        className="carousel"
        onPointerDown={(e) => (swipe.current = e.clientX)}
        onPointerUp={(e) => {
          const moved = swipe.current === null ? 0 : e.clientX - swipe.current;
          swipe.current = null;
          if (Math.abs(moved) > 40) go(at + (moved < 0 ? 1 : -1));
        }}
      >
        <div className="track" style={{ transform: `translateX(calc(${-at} * (86% + 10px)))` }}>
          {report.sources.map((s) => {
            const off = crossed.has(s.id);
            return (
              <article key={s.id} className="view" data-current={s.id === source} inert={s.id !== source}>
                <Paper report={report} sourceId={s.id} crossed={off} />
                <span className="live" data-tone={off || s.retracted ? "bad" : "ok"}>
                  <i />{off ? "Off" : s.retracted ? "Retracted" : "Counted"}
                </span>
                <div className="view-actions">
                  <a className="round" href={s.url} target="_blank" rel="noreferrer" aria-label={`Open ${s.name}`}><Icon name="link" /></a>
                  <button type="button" className="round" aria-label={`Full screen view of ${s.name}`} onClick={() => onLive(s.id)}><Icon name="expand" /></button>
                </div>
              </article>
            );
          })}
        </div>
      </div>

      <SlideAction
        key={`${source}-${crossed.has(source)}`}
        tone={crossed.has(source) ? "green" : "red"}
        label={crossed.has(source) ? "Bring source back" : "Cross out source"}
        onDone={() => onToggle(source)}
      />

      <LineCards report={report} crossed={crossed} onLine={onLine} />
      <p className="note">{linesUsing(report, source).length} line(s) quote {sourceById(report, source).short}. Sample report, written by hand.</p>
    </>
  );
}
