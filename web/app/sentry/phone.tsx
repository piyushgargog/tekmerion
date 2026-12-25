"use client";

import { useState } from "react";
import type { Crossed } from "@/lib/crossed";
import type { Report } from "@/lib/types";
import Agents from "./agents";
import Control from "./control";
import Home from "./home";
import Overlays from "./overlays";
import ReadReport from "./report";
import Sources from "./sources";
import { Icon, ThemeButton, type IconName } from "./ui";
import { useSentry, type Tab } from "./use-sentry";
import Welcome from "./welcome";

export const TABS: { id: Tab; icon: IconName; label: string; title: string }[] = [
  { id: "home", icon: "home", label: "Home", title: "My draft" },
  { id: "report", icon: "doc", label: "Report", title: "Report" },
  { id: "lines", icon: "bulb", label: "Lines", title: "Line strength" },
  { id: "sources", icon: "grid", label: "Sources", title: "Sources" },
  { id: "agents", icon: "pulse", label: "Agents", title: "Agents" },
];

// The mobile layout.
export default function Phone({ report, crossed, onCrossed, start }: {
  report: Report;
  crossed: Crossed;
  onCrossed: (next: Crossed) => void;
  start: Tab;
}) {
  const app = useSentry(report, crossed, onCrossed, start);
  const { tab, setTab, source, setSource, line, setLine, mode, setMode, run, setRun, hit, change, toggle, openLine, openLive, setSheet } = app;
  const meta = TABS.find((t) => t.id === tab)!;
  const [welcome, setWelcome] = useState(start === "home");

  if (welcome) {
    const enter = (to: Tab) => {
      setTab(to);
      setWelcome(false);
    };
    return (
      <section className="phone" aria-label="Phone showing Welcome">
        <div className="island" />
        <header className="top">
          <span className="avatar"><Icon name="quote" /></span>
          <h2 aria-hidden="true" />
          <ThemeButton />
        </header>
        <div className="screen">
          <Welcome app={app} onStart={() => enter("home")} onAgents={() => enter("agents")} />
        </div>
        <Overlays app={app} />
      </section>
    );
  }

  return (
    <section className="phone" aria-label={`Phone showing ${meta.label}`}>
      <div className="island" />
      <header className="top">
        {tab === "home" ? (
          <button type="button" className="avatar" aria-label="Welcome page" onClick={() => setWelcome(true)}><Icon name="quote" /></button>
        ) : (
          <button type="button" className="round" aria-label="Back to home" onClick={() => setTab("home")}><Icon name="back" /></button>
        )}
        <h2 key={tab}>{meta.title}</h2>
        <ThemeButton />
        <button type="button" className="round bell" aria-label={`Alerts: ${hit.length}`} onClick={() => setSheet({ kind: "alerts" })}>
          <span key={`bell-${hit.length}`} data-ring={hit.length > 0}><Icon name="bell" /></span>
          {hit.length > 0 && <b key={`count-${hit.length}`} className="badge">{hit.length}</b>}
        </button>
      </header>

      <div className="screen" key={tab}>
        {tab === "home" && (
          <>
            <p className="question">{report.question}</p>
            <Home report={report} crossed={crossed} source={source} onSource={setSource} onToggle={toggle} onLine={openLine} onLive={openLive} />
          </>
        )}
        {tab === "report" && <ReadReport report={report} crossed={crossed} onToggle={toggle} />}
        {tab === "lines" && <Control report={report} crossed={crossed} line={line} onLine={setLine} onChange={change} mode={mode} onMode={setMode} />}
        {tab === "sources" && <Sources report={report} crossed={crossed} onToggle={toggle} onMore={(id) => setSheet({ kind: "source", id })} />}
        {tab === "agents" && <Agents view={run} onView={setRun} />}
      </div>

      <nav className="dock" aria-label="Screens">
        {TABS.map((t) => (
          <button key={t.id} type="button" aria-label={t.label} aria-current={t.id === tab ? "page" : undefined} onClick={() => setTab(t.id)}>
            <Icon name={t.icon} size={20} />
          </button>
        ))}
      </nav>

      <Overlays app={app} />
    </section>
  );
}
