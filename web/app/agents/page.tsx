import type { Metadata } from "next";
import App from "../sentry/app";

export const metadata: Metadata = { title: "Tekmerion: agents" };

export default function Page() {
  return <App start="agents" />;
}
