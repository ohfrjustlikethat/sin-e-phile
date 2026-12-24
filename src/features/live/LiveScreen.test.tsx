import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { LiveScreen } from "./LiveScreen";

describe("Live Channels before they exist (E7)", () => {
  it("is a designed page, honest that it is not built, and says no playlist ships", () => {
    render(<LiveScreen />);
    expect(screen.getByRole("heading", { level: 1, name: "Live Channels" })).toBeInTheDocument();
    expect(screen.getByText(/Not built yet/)).toBeInTheDocument();
    expect(screen.getByText(/ships with none and suggests none/)).toBeInTheDocument();
  });
});
