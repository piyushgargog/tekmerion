"use client";

import { useState } from "react";
import type { Crossed } from "@/lib/crossed";
import type { Report } from "@/lib/types";
import { linesUsing, lineNumber } from "./model";
import { Icon, Segmented } from "./ui";

type Filter = "retracted" | "all" | "off";

export default function Sources({ report, crossed, onToggle, onMore }: {
  report: Report;
  crossed: Crossed;
  onToggle: (id: string) => void;
  onMore: (id: string) => void;
}) {
  const [filter, setFilter] = useState<Filter>("all");
  const retracted = report.sources.filter((s) => s.retracted);
  const off = report.sources.filter((s) => crossed.has(s.id));
  const uses = (id: string) => linesUsing(report, id).map((l) => lineNumber(report, l.id)).join(", ");

  return (
    <>
      <Segmented
        label="Which sources"
        value={filter}
        onChange={setFilter}
        items={[
          { id: "retracted", label: "Retracted", badge: retracted.length },
          { id: "all", label: "All" },
          { id: "off", label: "Crossed out", badge: off.length },
        ]}
      />
      <div key={filter} className="panel">
        {filter === "all" && (
          <div className="faces">
            {report.sources.map((s, i) => (
              <button key={s.id} type="button" className="face" data-bad={!!s.retracted} data-off={crossed.has(s.id)} style={{ animationDelay: `${i * 70}ms` }} onClick={() => onMore(s.id)}>
                <span className="monogram">{s.short[0]}</span>
                <span className="corners" />
                <b>{s.short}</b>
                <small>Lines {uses(s.id)}</small>
              </button>
            ))}
          </div>
        )}
        {filter !== "all" &&
          (filter === "retracted" ? retracted : off).map((s, i) => (
            <article key={s.id} className="card ask" style={{ animationDelay: `${i * 70}ms` }}>
              <div>
                <span className="face mini" data-bad={!!s.retracted} data-off={crossed.has(s.id)}>
                  <span className="monogram">{s.short[0]}</span>
                  <span className="corners" />
                </span>
                <p>
                  <b>{s.retracted ? "This source was retracted" : "You crossed this out"}</b>
                  <small>{s.name}{s.retracted ? `, retracted ${s.retracted}` : ""}. Quoted by lines {uses(s.id)}.</small>
                </p>
              </div>
              <div>
                <button type="button" className="primary" onClick={() => onToggle(s.id)}>{crossed.has(s.id) ? "Bring back" : "Cross out"}</button>
                <button type="button" className="ghost" onClick={() => onMore(s.id)}>More options</button>
              </div>
            </article>
          ))}
        {filter === "off" && !off.length && (
          <p className="empty"><Icon name="check" size={26} />Nothing is crossed out. Every source is counted.</p>
        )}
      </div>
    </>
  );
}
