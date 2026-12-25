import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { NO_CHANGES, useControls } from "@/lib/controls";
import { Remap } from "./Remap";

describe("Settings, Controller: keys and buttons (Appendix F, I62)", () => {
  afterEach(() => useControls.getState().set(NO_CHANGES));

  it("a key is changed by pressing the new one, and put back as it came", () => {
    render(<Remap />);
    fireEvent.click(screen.getByRole("button", { name: "Mute: M" }));
    expect(screen.getByRole("button", { name: "Mute: press a key" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "q" });
    expect(screen.getByRole("button", { name: "Mute: Q" })).toBeInTheDocument();
    expect(useControls.getState().controls.keys).toEqual({ mute: "q" });
    fireEvent.click(screen.getByRole("button", { name: "Keys as they came" }));
    expect(screen.getByRole("button", { name: "Mute: M" })).toBeInTheDocument();
  });

  it("Esc, or a fixed key, leaves it as it was", () => {
    render(<Remap />);
    fireEvent.click(screen.getByRole("button", { name: "Mute: M" }));
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.click(screen.getByRole("button", { name: "Mute: M" }));
    fireEvent.keyDown(window, { key: " " });
    expect(useControls.getState().controls.keys).toEqual({});
  });

  it("a button given another's job swaps with it", () => {
    render(<Remap />);
    fireEvent.change(screen.getByLabelText("Y"), { target: { value: "sound" } });
    expect(screen.getByLabelText("Y")).toHaveValue("sound");
    expect(screen.getByLabelText("X")).toHaveValue("subtitles");
    fireEvent.click(screen.getByRole("button", { name: "Buttons as they came" }));
    expect(screen.getByLabelText("Y")).toHaveValue("subtitles");
  });
});
