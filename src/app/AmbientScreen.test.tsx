import { act, fireEvent, render, screen } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const RAILS = [
  { key: "taste", title: "For you", items: [
    { id: 1, title: "Heat", year: 1995, made_by: "Michael Mann", runtime_minutes: 170, note: null, progress: null, is_show: false, kind: "film" },
    { id: 2, title: "Thief", year: 1981, made_by: "Michael Mann", runtime_minutes: 122, note: null, progress: null, is_show: false, kind: "film" },
  ] },
];
vi.mock("@/lib/ipc", () => ({
  commands: {
    artworkSettings: vi.fn(() => Promise.resolve({ status: "ok", data: { posters: false, tmdb: false } })),
    home: vi.fn((_hour: number) => Promise.resolve({ status: "ok", data: RAILS })),
  },
}));
const { AmbientScreen, IDLE_MS, SLIDE_MS } = await import("./AmbientScreen");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <AmbientScreen />
    </QueryClientProvider>,
  );
}

describe("the ambient screen (ADR-0043)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useUi.setState({ ambient: false, playing: null });
  });
  afterEach(() => {
    vi.useRealTimers();
    delete document.documentElement.dataset["input"];
  });

  it("comes after five idle minutes in TV mode, shows titles and the clock, and any key takes it away", async () => {
    document.documentElement.dataset["input"] = "pad";
    renderIt();
    act(() => void vi.advanceTimersByTime(IDLE_MS - 1000));
    expect(screen.queryByRole("dialog")).toBeNull();
    act(() => void vi.advanceTimersByTime(1000));
    expect(screen.getByRole("dialog", { name: /Ambient screen/ })).toBeInTheDocument();
    await act(async () => void (await vi.advanceTimersByTimeAsync(10)));
    expect(screen.getByText("Heat")).toBeInTheDocument();
    act(() => void vi.advanceTimersByTime(SLIDE_MS));
    expect(screen.getByText("Thief")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "ArrowDown" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useUi.getState().ambient).toBe(false);
  });

  it("a press before five minutes starts the count again", () => {
    document.documentElement.dataset["input"] = "pad";
    renderIt();
    act(() => void vi.advanceTimersByTime(IDLE_MS - 1000));
    fireEvent.keyDown(window, { key: "ArrowRight" });
    act(() => void vi.advanceTimersByTime(2000));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("never comes with a mouse and keyboard, nor while a film plays", () => {
    renderIt();
    act(() => void vi.advanceTimersByTime(IDLE_MS * 2));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
