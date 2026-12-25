import type { Metadata } from "next";
import Showcase from "../sentry/showcase";

export const metadata: Metadata = { title: "Tekmerion: mobile layout" };

export default function Page() {
  return <Showcase />;
}
