"use client";

import { useRef, useState, type PointerEvent } from "react";

const PATHS = {
  bell: "M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0",
  home: "M4 11 12 4l8 7v9h-5v-6H9v6H4z",
  doc: "M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6",
  bulb: "M9 17h6M10 20.5h4M12 3a6 6 0 0 0-3.5 10.9c.6.5 1 1.200 1 2V17h5v-1.100c0-.8.400-1.500 1-2A6 6 0 0 0 12 3z",
  grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  pulse: "M3 12h4l2.500-7 5 14 2.500-7h4",
  power: "M12 3v8M6.500 6.500a8 8 0 1 0 11 0",
  cross: "M6 6l12 12M18 6 6 18",
  check: "M5 12.500 10 17.500 19 7",
  warn: "M12 4 2.500 20h19zM12 10v4.500M12 17.300v.2",
  back: "M14.500 5 7.500 12l7 7",
  next: "M9.500 5l7 7-7 7",
  more: "M5 12h.100M12 12h.100M19 12h.100",
  expand: "M9 4H4v5M15 4h5v5M9 20H4v-5M15 20h5v-5",
  play: "M8 5v14l11-7z",
  pause: "M8 5v14M16 5v14",
  link: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
  quote: "M5 7h5v6c0 2-1.500 3.500-3.500 4M14 7h5v6c0 2-1.500 3.500-3.500 4",
  lines: "M4 6h16M4 12h16M4 18h10",
  sun: "M12 7.500a4.500 4.500 0 1 0 0 9 4.500 4.500 0 0 0 0-9M12 2v2.500M12 19.500V22M2 12h2.500M19.500 12H22M4.900 4.900l1.800 1.800M17.300 17.300l1.800 1.800M19.100 4.900l-1.800 1.800M6.700 17.300l-1.800 1.800",
  moon: "M20 14.500A8.500 8.500 0 0 1 9.500 4 8.500 8.500 0 1 0 20 14.500z",
  timer: "M12 8v5l3 2M9 2.500h6M12 5a8 8 0 1 0 0 16 8 8 0 0 0 0-16",
};
export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

// Swaps dark and light with a circle that opens from the button, where the browser can.
export function ThemeButton() {
  function flip(x: number, y: number) {
    const root = document.documentElement;
    const apply = () => {
      root.dataset.theme = root.dataset.theme === "light" ? "dark" : "light";
      try {
        localStorage.setItem("theme", root.dataset.theme);
      } catch {
        // Private mode: the choice lasts for this visit.
      }
    };
    if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return apply();
    root.style.setProperty("--wipe-x", `${x}px`);
    root.style.setProperty("--wipe-y", `${y}px`);
    document.startViewTransition(apply);
  }

  return (
    <button
      type="button"
      className="round"
      aria-label="Switch between light and dark"
      onClick={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        flip(box.left + box.width / 2, box.top + box.height / 2);
      }}
    >
      <span className="sun"><Icon name="sun" /></span>
      <span className="moon"><Icon name="moon" /></span>
    </button>
  );
}

export function Toggle({ on, onChange, label }: { on: boolean; onChange: () => void; label: string }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} className="toggle" onClick={onChange}>
      <span><Icon name="power" size={12} /></span>
    </button>
  );
}

export function Segmented<T extends string>({ items, value, onChange, label }: {
  items: { id: T; label: string; badge?: number }[];
  value: T;
  onChange: (id: T) => void;
  label: string;
}) {
  const at = items.findIndex((i) => i.id === value);
  return (
    <div className="segmented" role="group" aria-label={label}>
      <i className="segmented-pill" style={{ width: `calc((100% - 8px) / ${items.length})`, transform: `translateX(${at * 100}%)` }} />
      {items.map((item) => (
        <button key={item.id} type="button" aria-pressed={item.id === value} onClick={() => onChange(item.id)}>
          {item.label}
          {!!item.badge && <b key={item.badge} className="badge">{item.badge}</b>}
        </button>
      ))}
    </div>
  );
}

// Drag the knob to the end to act. A keyboard press on the knob does the same.
export function SlideAction({ label, tone, onDone }: { label: string; tone: "red" | "green"; onDone: () => void }) {
  const [x, setX] = useState(0);
  const drag = useRef<{ from: number; max: number } | null>(null);

  function down(e: PointerEvent<HTMLButtonElement>) {
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { from: e.clientX, max: e.currentTarget.parentElement!.clientWidth - e.currentTarget.offsetWidth - 10 };
  }
  function move(e: PointerEvent<HTMLButtonElement>) {
    if (drag.current) setX(Math.min(Math.max(e.clientX - drag.current.from, 0), drag.current.max));
  }
  function up() {
    const d = drag.current;
    drag.current = null;
    if (d && x > d.max * 0.75) onDone();
    setX(0);
  }

  return (
    <div className={`slide slide-${tone}`} data-dragging={x > 0}>
      <i className="slide-fill" style={{ width: x + 46 }} />
      <span className="slide-label">{label} <span className="chevrons" aria-hidden="true"><em>›</em><em>›</em><em>›</em></span></span>
      <button
        type="button"
        className="slide-knob"
        style={{ transform: `translateX(${x}px)` }}
        aria-label={label}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={up}
        onClick={(e) => e.detail === 0 && onDone()}
      >
        <Icon name={tone === "red" ? "cross" : "check"} />
      </button>
    </div>
  );
}
