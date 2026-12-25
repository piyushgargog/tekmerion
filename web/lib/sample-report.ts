// A sample report, written by hand from real papers. No AI made it.
// Same report as prototype/report.js, with one quote per claim.
import type { Report } from "./types.ts";

export const sampleReport: Report = {
  question: "Does using AI help students learn?",
  sources: [
    { id: "1", name: "Wang and Fan 2025", short: "Wang", about: "Combines 51 studies", retracted: "April 2026", url: "https://doi.org/10.1057/s41599-025-04787-y" },
    { id: "2", name: "Kestin et al. 2025", short: "Kestin", about: "Harvard physics trial", url: "https://pmc.ncbi.nlm.nih.gov/articles/PMC12179260/" },
    { id: "3", name: "Bastani et al. 2025", short: "Bastani", about: "Nearly 1,000 maths students", url: "https://pmc.ncbi.nlm.nih.gov/articles/PMC12232635/" },
    { id: "4", name: "LLAMA LIMA 2026", short: "LLAMA", about: "Combines 37 maths studies, not peer reviewed yet", includes: ["3"], url: "https://arxiv.org/abs/2601.18685" },
  ],
  claims: [
    { id: "wang", sourceId: "1", quote: "ChatGPT has a large positive impact on improving learning performance" },
    { id: "kestin", sourceId: "2", quote: "students learn significantly more in less time when using the AI tutor" },
    { id: "bastani-raise", sourceId: "3", quote: "having GPT-4 access while solving problems significantly improves performance" },
    { id: "bastani-drop", sourceId: "3", quote: "when access is subsequently taken away, students actually perform worse than those who never had access" },
    { id: "llama", sourceId: "4", quote: "Results indicate a robust overall positive effect" },
  ],
  lines: [
    { id: "a", text: "AI tutors can help students learn.", claimIds: ["wang", "kestin"] },
    {
      id: "b",
      text: "ChatGPT has a large positive effect on learning.",
      claimIds: ["wang"],
      repair: { text: "It depends how AI is used. A well-built tutor helped. A plain chatbot hurt later exam scores.", claimIds: ["kestin", "bastani-drop"] },
    },
    { id: "c", text: "So its broad use should be encouraged.", claimIds: [], restsOn: ["b"] },
    { id: "d", text: "AI can raise maths scores.", claimIds: ["bastani-raise", "llama"], note: "2 sources, but (4) already counts (3)" },
    { id: "e", text: "Take a plain chatbot away, and exam scores can drop.", claimIds: ["bastani-drop"] },
  ],
};
