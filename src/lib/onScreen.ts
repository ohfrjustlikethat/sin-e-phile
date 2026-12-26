import { useQuery } from "@tanstack/react-query";
import { commands } from "@/lib/ipc";

/** Whether this PC can say who is on screen (Tier 2), and whether its models are here (Phase 23, ADR-0064). */
export const FACES = ["faces-status"];

export function useFaces() {
  return useQuery({ queryKey: FACES, queryFn: () => commands.facesStatus(), staleTime: 60_000 });
}
