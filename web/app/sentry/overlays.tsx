"use client";

import { useEffect } from "react";
import { Paper } from "./home";
import { lineNumber, linesUsing, sourceById, STATE_ICON, STATE_LABEL } from "./model";
import { Icon } from "./ui";
import type { Sentry } from "./use-sentry";

// The toast, the bottom sheet and the full screen source view.
export default function Overlays({ app }: { app: Sentry }) {
  const { report, crossed, verdicts, hit, toggle, openLine, openLive, sheet, setSheet, live, setLive, asked, setAsked, toast } = app;
  const liveAt = report.sources.findIndex((s) => s.id === live);
  const step = (by: number) => openLive(report.sources[(liveAt + by + report.sources.length) % report.sources.length].id);

  useEffect(() => {
    const close = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setSheet(null);
      setLive(null);
    };
    addEventListener("keydown", close);
    return () => removeEventListener("keydown", close);
  }, [setSheet, setLive]);

  return (
    <>
      {toast && (
        <div key={toast.key} className="toast" data-state={toast.state} role="status">
          <Icon name={STATE_ICON[toast.state]} />
          <p><b>{toast.title}</b><small>{toast.text}</small></p>
        </div>
      )}

      {sheet && (
        <div className="shade-back" onClick={() => setSheet(null)}>
          <div className="sheet" role="dialog" aria-label={sheet.kind === "alerts" ? "Alerts" : "More options"} onClick={(e) => e.stopPropagation()}>
            <header>
              <b>{sheet.kind === "alerts" ? "Alerts" : sourceById(report, sheet.id).name}</b>
              <button type="button" className="round" aria-label="Close" autoFocus onClick={() => setSheet(null)}><Icon name="cross" /></button>
            </header>
            {sheet.kind === "alerts" ? (
              <>
                {!hit.length && <p className="empty"><Icon name="check" size={26} />All lines stand.</p>}
                {hit.map((l, i) => (
                  <button key={l.id} type="button" className="option" style={{ animationDelay: `${i * 60}ms` }} onClick={() => { setSheet(null); openLine(l.id); }}>
                    <Icon name={STATE_ICON[verdicts[l.id].state]} />
                    <span>Line {lineNumber(report, l.id)}: {STATE_LABEL[verdicts[l.id].state]}<small>{verdicts[l.id].why}</small></span>
                  </button>
                ))}
              </>
            ) : (
              <>
                <button type="button" className="option" onClick={() => { toggle(sheet.id); setSheet(null); }}>
                  <Icon name="power" /><span>{crossed.has(sheet.id) ? "Bring this source back" : "Cross out this source"}</span>
                </button>
                <button type="button" className="option" style={{ animationDelay: "60ms" }} onClick={() => { openLive(sheet.id); setSheet(null); }}>
                  <Icon name="quote" /><span>Show the quote</span>
                </button>
                {linesUsing(report, sheet.id).map((l, i) => (
                  <button key={l.id} type="button" className="option" style={{ animationDelay: `${120 + i * 60}ms` }} onClick={() => { setSheet(null); openLine(l.id); }}>
                    <Icon name="bulb" /><span>Open line {lineNumber(report, l.id)}</span>
                  </button>
                ))}
                <a className="option" style={{ animationDelay: "240ms" }} href={sourceById(report, sheet.id).url} target="_blank" rel="noreferrer">
                  <Icon name="link" /><span>Open the paper</span>
                </a>
              </>
            )}
          </div>
        </div>
      )}

      {live && (
        <div className="fullview" role="dialog" aria-label="Full screen source view">
          <Paper key={live} report={report} sourceId={live} crossed={crossed.has(live)} />
          <span className="found" key={`found-${live}`}>
            <span><Icon name={sourceById(report, live).retracted ? "warn" : "quote"} size={13} />{sourceById(report, live).retracted ? "Retracted source" : "Quote found"}</span>
          </span>
          <header>
            <button type="button" className="round" aria-label="Close full screen" autoFocus onClick={() => setLive(null)}><Icon name="back" /></button>
            <span className="live" data-tone={crossed.has(live) || sourceById(report, live).retracted ? "bad" : "ok"}><i />{sourceById(report, live).short}</span>
          </header>
          <div className="side">
            <button type="button" className="round" aria-label="Previous source" onClick={() => step(-1)}><Icon name="back" /></button>
            <button type="button" className="round" aria-label="Next source" onClick={() => step(1)}><Icon name="next" /></button>
            <button type="button" className="round" aria-label={crossed.has(live) ? "Bring back" : "Cross out"} onClick={() => toggle(live)}><Icon name="power" /></button>
          </div>
          {asked && sourceById(report, live).retracted && !crossed.has(live) && (
            <div className="popup">
              <b>Retracted source found</b>
              <small>It was retracted in {sourceById(report, live).retracted}. Cross it out and see what falls?</small>
              <button type="button" className="primary" onClick={() => toggle(live)}>Cross it out</button>
              <button type="button" className="ghost" onClick={() => setAsked(false)}>Close</button>
            </div>
          )}
        </div>
      )}
    </>
  );
}
