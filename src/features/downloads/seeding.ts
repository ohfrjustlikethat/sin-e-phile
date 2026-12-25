/**
 * Appendix F, I49: the seeding rules a person chooses from, in Settings, Network (the default) and on each download
 * (its own). Stored as the backend reads them: "stop", "ratio:<tenths>", "hours:<hours>", "keep"
 * (crates/downloads/src/backend.rs seeding_rule).
 */
export const SEEDING_CHOICES = [
  { value: "stop", label: "Stop sharing when it finishes" },
  { value: "ratio:10", label: "Share back as much as it took" },
  { value: "hours:24", label: "Share for a day" },
  { value: "keep", label: "Keep sharing" },
] as const;

export type SeedingChoice = (typeof SEEDING_CHOICES)[number]["value"];

interface Stored {
  keep_seeding: boolean;
  seed_ratio_tenths: number | null;
  seed_hours: number | null;
}

/** The default rule's choice, from Settings, Network's stored values. */
export function choiceOf(s: Stored): SeedingChoice {
  if (!s.keep_seeding) return "stop";
  if (s.seed_ratio_tenths !== null) return "ratio:10";
  if (s.seed_hours !== null) return "hours:24";
  return "keep";
}

/** The stored values for a choice. */
export function storedOf(choice: SeedingChoice): Stored {
  switch (choice) {
    case "stop":
      return { keep_seeding: false, seed_ratio_tenths: null, seed_hours: null };
    case "ratio:10":
      return { keep_seeding: true, seed_ratio_tenths: 10, seed_hours: null };
    case "hours:24":
      return { keep_seeding: true, seed_ratio_tenths: null, seed_hours: 24 };
    case "keep":
      return { keep_seeding: true, seed_ratio_tenths: null, seed_hours: null };
  }
}
