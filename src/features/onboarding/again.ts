import { create } from "zustand";

/**
 * Appendix F, I56: the first run, opened again from Settings. Nothing is undone by opening it: each step saves what it
 * sets, as the first time, and it can be left at any step.
 */
export const useFirstRunAgain = create<{ open: boolean; set: (open: boolean) => void }>((set) => ({
  open: false,
  set: (open) => set({ open }),
}));
