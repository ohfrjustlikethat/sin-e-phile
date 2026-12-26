import { ToastStack } from "@/design-system";
import { useToasts } from "@/lib/toast";

/**
 * The app's messages over the picture. The page's own place for them is under the native video window, where "Saved to
 * Pictures" and "playing without sound" were said to nobody (Phase 25, found in the real window); here each is cut out
 * of the video like the player's other parts, at the top, clear of everything else that opens over a film.
 */
export function PlayerNotices() {
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);
  return <ToastStack over toasts={toasts} onDismiss={dismiss} />;
}
