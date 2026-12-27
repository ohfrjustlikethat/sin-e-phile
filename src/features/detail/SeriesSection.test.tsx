/**
 * A show's page while something is still being learnt of it (ADR-0072): when its next episode airs is asked of AniList as
 * the page opens, and is said as soon as it is known.
 */
import { act, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const airing = vi.hoisted(() => ({ now: null as { episode: number; airs_at: number } | null }));
const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const commands = {
  seriesDetail: vi.fn((_id: number) =>
    ok({
      seasons: [{ number: 1, episodes: 1, to_fetch: 0 }], next_airing: airing.now, watched: 0, on_this_pc: 0,
      also_here: [], up_next: null, keep_next: 0, any_will_do: true,
    }),
  ),
  seasonEpisodes: vi.fn(() => ok([])),
  seasonFetch: vi.fn(() => Promise.resolve(null)),
  showFollowed: vi.fn(() => ok(false)),
  findEpisodes: vi.fn(() => ok(0)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const on = vi.hoisted(() => ({}) as Record<string, (payload: unknown) => void>);
vi.mock("@/lib/events", () => ({
  onEvent: (name: string, run: (payload: unknown) => void) => {
    on[name] = run;
    return () => {};
  },
}));
const { SeriesSection } = await import("./SeriesSection");

beforeEach(() => {
  airing.now = null;
  vi.clearAllMocks();
});

describe("a show's page", () => {
  it("says when the next episode airs as soon as it is known", async () => {
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <SeriesSection id={7} />
      </QueryClientProvider>,
    );
    await waitFor(() => expect(commands.seasonEpisodes).toHaveBeenCalled());
    expect(screen.queryByLabelText("Next episode")).toBeNull();
    airing.now = { episode: 7, airs_at: 4_102_444_800 };
    // Another show's is not this one's to ask about again.
    act(() => on["series-airing"]?.(8));
    expect(commands.seriesDetail).toHaveBeenCalledTimes(1);
    act(() => on["series-airing"]?.(7));
    expect(await screen.findByLabelText("Next episode")).toHaveTextContent(/^Episode 7 airs on/);
  });
});
