"use client";

import { useEffect, useRef, type ReactNode } from "react";
import type { Crossed } from "@/lib/crossed";
import type { Report } from "@/lib/types";
import { ActivityList, AgentCards, MockNote, Monitor, NowList, PlanChange, useRunPlayer } from "./agents";
import { BulbTab, CurtainTab, MeterTab } from "./control";
import { LineCards, Paper } from "./home";
import { lineNumber, linesUsing, sourceById } from "./model";
import Overlays from "./overlays";
import { TABS } from "./phone";
import ReadReport from "./report";
import Sources from "./sources";
import { Icon, SlideAction, ThemeButton } from "./ui";
import { useSentry, type Sentry, type Tab } from "./use-sentry";
import Welcome from "./welcome";

type Next = { id: string; label: string };

const go = (id: string) => document.getElementById(id)?.scrollIntoView();

// One thing per screen. It comes in as you scroll to it, and offers the way to the next.
function Screen({ id, title, next, children }: { id: string; title: string; next?: Next; children: ReactNode }) {
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    const seen = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      (entry.target as HTMLElement).dataset.seen = "";
      seen.disconnect();
    }, { threshold: 0.2 });
    seen.observe(ref.current!);
    return () => seen.disconnect();
  }, []);

  return (
    <section ref={ref} id={id} className={`full full-${id}`} aria-label={title}>
      <h2>{title}</h2>
      <div className="full-body">{children}</div>
      {next && (
        <button type="button" className="more" onClick={() => go(next.id)}>
          {next.label} <span aria-hidden="true">↓</span>
        </button>
      )}
    </section>
  );
}

function LineChips({ app }: { app: Sentry }) {
  return (
    <div className="chips" role="group" aria-label="Lines">
      {app.report.lines.map((l, i) => (
        <button key={l.id} type="button" className="chip" aria-pressed={l.id === app.line} onClick={() => app.setLine(l.id)}>Line {i + 1}</button>
      ))}
    </div>
  );
}

function HomeBoard({ app }: { app: Sentry }) {
  const { report, crossed, source, setSource, toggle, openLive, line, setLine, change } = app;
  const current = sourceById(report, source);
  const off = crossed.has(source);
  return (
    <>
      <Screen id="welcome" title="Welcome" next={{ id: "sources", label: "Sources" }}>
        <Welcome app={app} onStart={() => go("sources")} onAgents={() => app.setTab("agents")} />
      </Screen>
      <Screen id="sources" title="Sources" next={{ id: "draft", label: "Lines of the draft" }}>
        <div className="chips" role="group" aria-label="Sources">
          {report.sources.map((s) => (
            <button key={s.id} type="button" className="chip" aria-pressed={s.id === source} data-off={crossed.has(s.id)} onClick={() => setSource(s.id)}>({s.id}) {s.short}</button>
          ))}
        </div>
        <article className="view big-view" key={source}>
          <Paper report={report} sourceId={source} crossed={off} />
          <span className="live" data-tone={off || current.retracted ? "bad" : "ok"}><i />{off ? "Off" : current.retracted ? "Retracted" : "Counted"}</span>
          <div className="view-actions">
            <a className="round" href={current.url} target="_blank" rel="noreferrer" aria-label={`Open ${current.name}`}><Icon name="link" /></a>
            <button type="button" className="round" aria-label={`Full screen view of ${current.name}`} onClick={() => openLive(source)}><Icon name="expand" /></button>
          </div>
        </article>
        <SlideAction key={`${source}-${off}`} tone={off ? "green" : "red"} label={off ? "Bring source back" : "Cross out source"} onDone={() => toggle(source)} />
        <p className="note">Quoted by line {linesUsing(report, source).map((l) => lineNumber(report, l.id)).join(", ")}.</p>
      </Screen>
      <Screen id="draft" title="Lines of the draft" next={{ id: "proof", label: "The proof behind a line" }}>
        <p className="note">Tap a line to see its proof.</p>
        <LineCards report={report} crossed={crossed} current={line} onLine={(id) => { setLine(id); go("proof"); }} />
      </Screen>
      <Screen id="proof" title={`Line ${lineNumber(report, line)}: its proof`}>
        <LineChips app={app} />
        <div className="proof-split">
          <BulbTab key={line} report={report} crossed={crossed} line={line} onChange={change} />
        </div>
      </Screen>
    </>
  );
}

function LinesBoard({ app }: { app: Sentry }) {
  const { report, crossed, line, change } = app;
  return (
    <>
      <Screen id="bulb" title="Bulb: one line's proof" next={{ id: "meter", label: "The whole report" }}>
        <LineChips app={app} />
        <div className="proof-split"><BulbTab key={line} report={report} crossed={crossed} line={line} onChange={change} /></div>
      </Screen>
      <Screen id="meter" title="Meter: the whole report" next={{ id: "curtain", label: "The exact quotes" }}>
        <MeterTab report={report} crossed={crossed} onChange={change} />
      </Screen>
      <Screen id="curtain" title="Curtain: the exact quotes">
        <LineChips app={app} />
        <CurtainTab report={report} crossed={crossed} line={line} />
      </Screen>
    </>
  );
}

function SourcesBoard({ app }: { app: Sentry }) {
  const { report, crossed, toggle, setSheet, change } = app;
  return (
    <>
      <Screen id="every" title="Every source" next={{ id: "effect", label: "What it does to the report" }}>
        <Sources report={report} crossed={crossed} onToggle={toggle} onMore={(id) => setSheet({ kind: "source", id })} />
      </Screen>
      <Screen id="effect" title="What it does to the report">
        <MeterTab report={report} crossed={crossed} onChange={change} />
      </Screen>
    </>
  );
}

function AgentsBoard({ app }: { app: Sentry }) {
  const { run, setRun } = app;
  useRunPlayer({ view: run, onView: setRun });
  return (
    <>
      <Screen id="now" title="Working now" next={{ id: "six", label: "The six agents" }}>
        <div className="now-split">
          <div><Monitor view={run} onView={setRun} /></div>
          <div>
            <PlanChange step={run.step} />
            <NowList step={run.step} />
            <MockNote />
          </div>
        </div>
      </Screen>
      <Screen id="six" title="The six agents" next={{ id: "activity", label: "Activity" }}>
        <AgentCards step={run.step} />
      </Screen>
      <Screen id="activity" title="Activity">
        <ActivityList view={run} onView={setRun} />
      </Screen>
    </>
  );
}

// The web layout: the same pieces as the phone, laid out side by side.
export default function Web({ report, crossed, onCrossed, start }: {
  report: Report;
  crossed: Crossed;
  onCrossed: (next: Crossed) => void;
  start: Tab;
}) {
  const app = useSentry(report, crossed, onCrossed, start);
  const { tab, setTab, hit, setSheet } = app;

  // A new tab starts at its first screen.
  useEffect(() => {
    window.scrollTo({ top: 0, behavior: "instant" });
  }, [tab]);

  return (
    <div className="web">
      <div className="web-bar">
        <header className="web-top">
          <nav className="web-nav" aria-label="Screens">
            {TABS.map((t) => (
              <button key={t.id} type="button" aria-current={t.id === tab ? "page" : undefined} onClick={() => { setTab(t.id); window.scrollTo({ top: 0, behavior: "instant" }); }}>
                <Icon name={t.icon} />{t.label}
              </button>
            ))}
          </nav>
          <div className="web-actions">
            <ThemeButton />
            <button type="button" className="round bell" aria-label={`Alerts: ${hit.length}`} onClick={() => setSheet({ kind: "alerts" })}>
              <span key={`bell-${hit.length}`} data-ring={hit.length > 0}><Icon name="bell" /></span>
              {hit.length > 0 && <b key={`count-${hit.length}`} className="badge">{hit.length}</b>}
            </button>
          </div>
        </header>
      </div>

      <main key={tab}>
        {tab === "home" && <HomeBoard app={app} />}
        {tab === "report" && <ReadReport report={report} crossed={app.crossed} onToggle={app.toggle} />}
        {tab === "lines" && <LinesBoard app={app} />}
        {tab === "sources" && <SourcesBoard app={app} />}
        {tab === "agents" && <AgentsBoard app={app} />}
      </main>
      <footer>Sample report, written by hand from real papers. No AI made it.</footer>

      <Overlays app={app} />
    </div>
  );
}
