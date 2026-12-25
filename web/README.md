# Tekmerion web

The report screen (issue #13). Next.js, TypeScript.

- `/`: the report. Phone screens get the mobile layout, wider ones the web layout.
- `/mobile`: the mobile layout in three phone frames, to show it on a computer.

Both layouts have a dark and a light theme and share their pieces (`app/sentry/`). The look was chosen by the
team, after a smart home app design; all drawing is done here in code. Red Hat Text is under the SIL Open Font
License (`app/fonts/`).

The report is a sample written by hand (`lib/sample-report.ts`). No AI runs in it, and it isn't connected to the
backend yet. The cross-out rule in `lib/judge.ts` is a copy of the prototype's, to be replaced by the backend's
answer once #4 is done. The data shape in `lib/types.ts` follows the proposal in #3, which isn't agreed yet.

    npm install
    npm run dev      # http://localhost:3000
    npm test         # the cross-out rule
    npm run build
