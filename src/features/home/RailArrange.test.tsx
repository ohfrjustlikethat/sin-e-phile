import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { HomeArrangement } from "@/lib/ipc";

let stored: HomeArrangement = { hidden: [], pinned: [] };
vi.mock("@/lib/ipc", () => ({
  commands: {
    homeArrangement: vi.fn(async () => ({ status: "ok", data: stored })),
    setHomeArrangement: vi.fn(async (a: HomeArrangement) => {
      stored = a;
      return { status: "ok", data: null };
    }),
  },
}));
const { RailArrange, HomeArrangementSettings, moved } = await import("./RailArrange");

const wrap = (ui: React.ReactNode) =>
  render(<QueryClientProvider client={new QueryClient()}>{ui}</QueryClientProvider>);

describe("Home per profile: rails pinned, moved and hidden (I44)", () => {
  it("moves a pinned rail within the pinned order, and no further", () => {
    expect(moved(["a", "b", "c"], "b", -1)).toEqual(["b", "a", "c"]);
    expect(moved(["a", "b", "c"], "c", 1)).toEqual(["a", "b", "c"]);
  });

  it("Arrange pins a rail, hides it, and Settings shows it again", async () => {
    stored = { hidden: [], pinned: ["new"] };
    wrap(<RailArrange railKey="loved" title="Widely loved" />);
    // Not before the arrangement is read: a pin then would save over it.
    await waitFor(() => expect(screen.getByRole("button", { name: "Arrange Widely loved" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Arrange Widely loved" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Pin to top" })).toHaveFocus());
    fireEvent.click(screen.getByRole("button", { name: "Pin to top" }));
    await waitFor(() => expect(stored.pinned).toEqual(["new", "loved"]));
    expect(await screen.findByRole("button", { name: "Move up" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Move down" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Move up" }));
    await waitFor(() => expect(stored.pinned).toEqual(["loved", "new"]));
    fireEvent.click(screen.getByRole("button", { name: "Hide from Home" }));
    await waitFor(() => expect(stored).toEqual({ hidden: [{ key: "loved", title: "Widely loved" }], pinned: ["new"] }));

    wrap(<HomeArrangementSettings name="Jon" />);
    fireEvent.click(await screen.findByRole("button", { name: "Show on Home again" }));
    await waitFor(() => expect(stored.hidden).toEqual([]));
  });
});
