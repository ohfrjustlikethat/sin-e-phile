import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
let on: number[] = [];
const commands = {
  lists: vi.fn(() => ok([{ id: 4, name: "Silent", description: null, count: 1 }, { id: 5, name: "Date night", description: null, count: 0 }])),
  titleLists: vi.fn(() => ok([...on])),
  addToList: vi.fn((list: number) => { on.push(list); return ok(true); }),
  removeFromList: vi.fn((list: number) => { on = on.filter((l) => l !== list); return ok(true); }),
  createList: vi.fn(() => ok(6)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { ListsAction } = await import("./ListsAction");

function renderIt() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <ListsAction id={7} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  on = [4];
});

describe("ListsAction (Phase 20, 20.1)", () => {
  it("says how many lists the title is on, and opens them as toggles", async () => {
    renderIt();
    const button = await screen.findByRole("button", { name: "On 1 list" });
    fireEvent.click(button);
    expect(screen.getByRole("checkbox", { name: "Silent" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("checkbox", { name: "Date night" })).toHaveAttribute("aria-checked", "false");
  });

  it("a toggle puts the title on a list or takes it off", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "On 1 list" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Date night" }));
    await waitFor(() => expect(commands.addToList).toHaveBeenCalledWith(5, 7));
    expect(await screen.findByRole("button", { name: "On 2 lists" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox", { name: "Silent" }));
    await waitFor(() => expect(commands.removeFromList).toHaveBeenCalledWith(4, 7));
  });

  it("a new list is made with the title already on it", async () => {
    renderIt();
    fireEvent.click(await screen.findByRole("button", { name: "On 1 list" }));
    fireEvent.change(screen.getByLabelText("A new list"), { target: { value: "Murnau" } });
    fireEvent.click(screen.getByRole("button", { name: "Make it" }));
    await waitFor(() => expect(commands.addToList).toHaveBeenCalledWith(6, 7));
    expect(commands.createList).toHaveBeenCalledWith("Murnau", null);
  });
});

describe("ListsAction by pad and keyboard (Phase 20, 20.1)", () => {
  it("opening puts focus on the first list, and Back closes it, returning focus to the button", async () => {
    const { useUi } = await import("@/lib/store");
    renderIt();
    const button = await screen.findByRole("button", { name: "On 1 list" });
    fireEvent.click(button);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("checkbox", { name: "Silent" })));
    // The app's Back (Escape, Backspace, the pad's B) takes the panel's step first.
    expect(useUi.getState().back()).toBe(true);
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Your lists" })).not.toBeInTheDocument());
    // Focus goes back just after the panel has gone, not with it.
    await waitFor(() => expect(document.activeElement).toBe(button));
    expect(useUi.getState().panelBack).toBeNull();
  });
});
