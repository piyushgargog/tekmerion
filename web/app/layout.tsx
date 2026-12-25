import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import "./globals.css";
import "./sentry/sentry.css";

// Red Hat Text, SIL Open Font License (see fonts/). It ships with the site, so nothing loads from outside.
const redHat = localFont({ src: "./fonts/red-hat.woff2", weight: "300 700", variable: "--font-redhat" });

export const metadata: Metadata = {
  title: "Tekmerion: report",
  description: "A research report you can test. Cross out a source and see which lines fall.",
};
export const viewport: Viewport = { width: "device-width", initialScale: 1, viewportFit: "cover" };

// Runs before the first paint, so the page never flashes the wrong theme.
const setTheme = `try{var t=localStorage.getItem("theme")}catch(e){}document.documentElement.dataset.theme=t||(matchMedia("(prefers-color-scheme: light)").matches?"light":"dark")`;

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={redHat.variable} suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: setTheme }} />
      </head>
      <body>{children}</body>
    </html>
  );
}
