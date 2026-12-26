import { useEffect } from "react";
import { onEvent } from "@/lib/events";
import { toast } from "@/lib/toast";

/** A recording that began, ended or was lost says so wherever the person is (Phase 25), as downloads do. */
export function LiveNotices() {
  useEffect(() => onEvent<string>("live-notice", (line) => toast(line, "neutral")), []);
  return null;
}
