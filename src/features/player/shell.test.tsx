import { act, fireEvent, render } from "@testing-library/react";
import { useState } from "react";
import { flushSync } from "react-dom";
import { describe, expect, it, vi } from "vitest";

vi.mock("@/lib/ipc", () => ({ commands: {} }));
const { usePlayerKeys } = await import("./shell");
const { sendPlayerIntent } = await import("./intentBus");

describe("the players' keys (Phase 25)", () => {
  it("a key that draws the player again is still the player's, and reaches its newest handler", () => {
    const heard: string[] = [];
    let again: () => void = () => {};
    function Player() {
      const [n, setN] = useState(0);
      again = () => setN((v) => v + 1);
      usePlayerKeys(
        (e) => heard.push(`${e.key} ${n}`),
        () => {
          heard.push(`pad ${n}`);
          return true;
        },
      );
      return null;
    }
    // As the first key after the pad does: TV mode ends inside the key's own event, before the player hears it.
    const first = () => flushSync(() => again());
    window.addEventListener("keydown", first);
    const { unmount } = render(<Player />);
    fireEvent.keyDown(window, { key: "1" });
    fireEvent.keyDown(window, { key: "2" });
    act(() => void sendPlayerIntent({ kind: "toggle_pause" }));
    expect(heard).toEqual(["1 1", "2 2", "pad 2"]);
    window.removeEventListener("keydown", first);
    unmount();
    fireEvent.keyDown(window, { key: "3" });
    expect(sendPlayerIntent({ kind: "toggle_pause" })).toBe(false);
    expect(heard).toHaveLength(3);
  });
});
