"use client";

import type { Crossed } from "@/lib/crossed";
import { judge, repairFor, sourcesOf } from "@/lib/judge";
import type { Report } from "@/lib/types";
import { lineNumber, NO_REPAIR, sourceById, STATE_ICON, STATE_LABEL } from "./model";
import { Icon } from "./ui";

const cites = (report: Report, claimIds: string[]) => sourcesOf(report, claimIds).map((id) => `(${id})`).join(" ");

// The exact words a line rests on, each with the paper they come from.
function Quotes({ report, crossed, claimIds }: { report: Report; crossed: Crossed; claimIds: string[] }) {
  return (
    <ul className="read-quotes">
      {claimIds.map((id) => {
        const claim = report.claims.find((c) => c.id === id)!;
        const source = sourceById(report, claim.sourceId);
        const off = crossed.has(source.id);
        return (
          <li key={id} data-off={off}>
            <blockquote>“{claim.quote}”</blockquote>
            <small>({source.id}) {source.name}{source.retracted && `, retracted ${source.retracted}`}{off && ", crossed out"}</small>
          </li>
        );
      })}
    </ul>
  );
}

// The whole report, to read from top to bottom, with what each line rests on.
export default function ReadReport({ report, crossed, onToggle }: {
  report: Report;
  crossed: Crossed;
  onToggle: (id: string) => void;
}) {
  const verdicts = judge(report, crossed);
  const standing = report.lines.filter((l) => verdicts[l.id].state === "stands").length;

  return (
    <article className="read">
      <header>
        <h3>{report.question}</h3>
        <p className="note">{standing} of {report.lines.length} lines stand. Tap a source to cross it out or bring it back.</p>
        <div className="chips" role="group" aria-label="Crossed out sources">
          {report.sources.map((s) => (
            <button key={s.id} type="button" className="chip" aria-pressed={crossed.has(s.id)} data-off={crossed.has(s.id)} onClick={() => onToggle(s.id)}>({s.id}) {s.short}</button>
          ))}
        </div>
      </header>

      <ol className="read-lines">
        {report.lines.map((line) => {
          const v = verdicts[line.id];
          const repair = v.state === "falls" ? repairFor(report, line, crossed) : null;
          return (
            <li key={line.id} data-state={v.state}>
              <span className="status"><Icon name={STATE_ICON[v.state]} size={12} />Line {lineNumber(report, line.id)}: {STATE_LABEL[v.state]}</span>
              <p className="read-text">{line.text} {cites(report, line.claimIds)}</p>
              {v.why && <small>{v.why}</small>}
              {line.claimIds.length ? (
                <Quotes report={report} crossed={crossed} claimIds={line.claimIds} />
              ) : (
                <small>It quotes no paper. It rests on {(line.restsOn ?? []).map((id) => `line ${lineNumber(report, id)}`).join(", ")}.</small>
              )}
              {repair && (
                <div className="read-repair">
                  <b>New line</b>
                  <p>{repair.text} {cites(report, repair.claimIds)}</p>
                  <Quotes report={report} crossed={crossed} claimIds={repair.claimIds} />
                  <small>Rewritten by hand. The agents will do this step.</small>
                </div>
              )}
              {v.state === "falls" && !repair && <small className="next-step">{NO_REPAIR}</small>}
            </li>
          );
        })}
      </ol>

      <h4>Sources</h4>
      <ul className="read-sources">
        {report.sources.map((s) => (
          <li key={s.id} data-off={crossed.has(s.id)}>
            <a href={s.url} target="_blank" rel="noreferrer">({s.id}) {s.name} <Icon name="link" size={14} /></a>
            <small>
              {s.about}
              {s.includes && `. Already counts ${s.includes.map((id) => `(${id})`).join(" ")}`}
              {s.retracted && `. Retracted ${s.retracted}`}
            </small>
          </li>
        ))}
      </ul>
      <p className="note read-made">Sample report, written by hand from real papers. No AI made it.</p>
    </article>
  );
}
