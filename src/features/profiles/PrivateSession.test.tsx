import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
let on = false;
const commands = {
  privateSession: vi.fn(() => ok(on)),
  setPrivateSession: vi.fn((next: boolean) => {
    on = next;
    return ok(null);
  }),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { PrivateMark, PrivateToggle } = await import("./PrivateSession");

function renderIt() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <PrivateMark />
      <PrivateToggle />
    </QueryClientProvider>,
  );
}

describe("a private session (Appendix F, I59)", () => {
  it("is off by default and the masthead shows nothing; turned on, it says so, and pressing the mark ends it", async () => {
    on = false;
    renderIt();
    const toggle = await screen.findByRole("switch", { name: "Private session" });
    expect(screen.queryByRole("button", { name: /Private session: on/ })).not.toBeInTheDocument();
    fireEvent.click(toggle);
    await waitFor(() => expect(commands.setPrivateSession).toHaveBeenCalledWith(true));
    const mark = await screen.findByRole("button", { name: "Private session: on. End it" });
    fireEvent.click(mark);
    await waitFor(() => expect(commands.setPrivateSession).toHaveBeenLastCalledWith(false));
    await waitFor(() => expect(screen.queryByRole("button", { name: /Private session: on/ })).not.toBeInTheDocument());
  });
});
