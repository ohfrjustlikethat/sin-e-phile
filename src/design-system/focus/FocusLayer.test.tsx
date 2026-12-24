import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FocusLayer, useScreenHints } from "./FocusLayer";
import { HINT_SHOW_MS, resetPadSessionsForTest, useControllerSettings } from "@/lib/controllerSettings";

/** ADR-0042: the ring shows for keyboard and pad, never the mouse; hints follow the screen. */

const html = document.documentElement;

function Screen() {
  useScreenHints([
    ["A", "Play"],
    ["B", "Back"],
  ]);
  return null;
}

describe("FocusLayer", () => {
  afterEach(() => {
    delete html.dataset["input"];
    delete html.dataset["focusVisible"];
  });

  it("a key shows focus, the mouse hides it", () => {
    render(<FocusLayer />);
    expect(html.dataset["focusRing"]).toBe("");
    fireEvent.keyDown(window, { key: "Tab" });
    expect(html.dataset["focusVisible"]).toBe("true");
    fireEvent.pointerDown(window);
    expect(html.dataset["focusVisible"]).toBe("false");
  });

  it("draws one ring element outside the app root", () => {
    render(<FocusLayer />);
    expect(document.body.querySelectorAll(":scope > [data-focus-ring-el]")).toHaveLength(1);
  });

  it("shows the button hints only with a pad, and the current screen's", async () => {
    render(
      <>
        <FocusLayer />
        <Screen />
      </>,
    );
    expect(screen.queryByRole("note", { name: "Controller buttons" })).toBeNull();
    await act(async () => {
      html.dataset["input"] = "pad";
      await Promise.resolve(); // let the MutationObserver deliver
    });
    const bar = await screen.findByRole("note", { name: "Controller buttons" });
    expect(bar).toHaveTextContent("Play");
    expect(bar).not.toHaveTextContent("Search");
  });

  describe("hints that fade (Appendix F, I57)", () => {
    afterEach(() => {
      vi.useRealTimers();
      localStorage.clear();
      resetPadSessionsForTest();
      useControllerSettings.getState().set({ keepHints: false });
    });
    const open = (sessions: number) => {
      vi.useFakeTimers();
      localStorage.setItem("sinephile.padSessions", String(sessions));
      resetPadSessionsForTest();
      html.dataset["input"] = "pad";
      render(
        <>
          <FocusLayer />
          <Screen />
        </>,
      );
      return screen.getByRole("note", { name: "Controller buttons" });
    };

    it("stay through the first five sessions with a pad", () => {
      const bar = open(4);
      act(() => void vi.advanceTimersByTime(HINT_SHOW_MS * 3));
      expect(bar).not.toHaveAttribute("data-faded");
    });

    it("once learnt, show as a screen opens and fade; the setting keeps them", () => {
      const bar = open(5);
      expect(bar).not.toHaveAttribute("data-faded");
      act(() => void vi.advanceTimersByTime(HINT_SHOW_MS));
      expect(bar).toHaveAttribute("data-faded");
      act(() => useControllerSettings.getState().set({ keepHints: true }));
      expect(screen.getByRole("note", { name: "Controller buttons" })).not.toHaveAttribute("data-faded");
    });
  });
});
