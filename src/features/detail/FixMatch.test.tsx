import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const commands = {
  titleFiles: vi.fn((_id: number) => ok([{ file_id: 5, name: "Heat.1986.mkv" }])),
  search: vi.fn((_q: string, _n: number) =>
    ok({ hits: [{ id: 8, title: "Heat", year: 1995, kind: "film", why: "exact_title", made_by: "Michael Mann", runtime_minutes: 170, excerpt: null }],
      searchable_titles: 1, catalogue_partial: false, semantic: true, ready: true, person: null }),
  ),
  resolveReview: vi.fn((_file: number, _item: number) => ok(0)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { FixMatch } = await import("./FixMatch");

describe("Fix the match from a title's page (I23)", () => {
  it("lists the files, finds the right title, and settles every file to it", async () => {
    useUi.setState({ detail: 3 });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <FixMatch id={3} title="Heat (1986)" />
      </QueryClientProvider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: /Fix the match/ }));
    expect(screen.getByText("Heat.1986.mkv")).toBeInTheDocument();
    fireEvent.change(screen.getByRole("textbox", { name: "Search for the right title" }), { target: { value: "heat" } });
    await waitFor(() => expect(commands.search).toHaveBeenCalled());
    fireEvent.click(await screen.findByRole("button", { name: /^Heat/ }));
    await waitFor(() => expect(commands.resolveReview).toHaveBeenCalledWith(5, 8));
    await waitFor(() => expect(useUi.getState().detail).toBe(8));
  });

  it("is not there when no file on this PC is taken to be the title", async () => {
    commands.titleFiles.mockImplementationOnce(() => ok([]));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={client}>
        <FixMatch id={4} title="Thief" />
      </QueryClientProvider>,
    );
    await waitFor(() => expect(commands.titleFiles).toHaveBeenCalledWith(4));
    expect(container.textContent).toBe("");
  });
});
