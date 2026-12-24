import { render, screen, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const card = (id: number, title: string, year: number) => ({
  id, title, year, made_by: null, runtime_minutes: null, note: null, progress: null, is_show: false, kind: "film" as const,
});
const commands = {
  personWorks: vi.fn((_id: number) =>
    ok({
      works: [
        { card: card(1, "Thief", 1981), part: "directed" },
        { card: card(2, "Heat", 1995), part: "directed" },
        { card: card(3, "Ali", 2001), part: "written" },
      ],
      seen: [2],
    }),
  ),
  artworkSettings: vi.fn(() => ok({ posters: false, tmdb: false })),
  poster: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { PersonScreen } = await import("./PersonScreen");

describe("a person's page (I46)", () => {
  it("lists their films newest first, says what they did, and how many this profile has seen", async () => {
    useUi.setState({ personNames: { 9: "Michael Mann" }, detail: -9 });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <PersonScreen />
      </QueryClientProvider>,
    );
    expect(screen.getByRole("heading", { level: 1, name: "Michael Mann" })).toBeInTheDocument();
    expect(await screen.findByText("3 titles · seen 1 of 3")).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Michael Mann's films and shows" });
    const names = within(list).getAllByRole("button").map((b) => b.getAttribute("aria-label")?.split(",")[0]);
    expect(names).toEqual(["Ali", "Heat", "Thief"]);
    expect(commands.personWorks).toHaveBeenCalledWith(9);
    expect(within(list).getByRole("button", { name: /^Heat, Directed · Seen/ })).toBeInTheDocument();
  });
});
