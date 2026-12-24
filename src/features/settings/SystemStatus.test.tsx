import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const DAY = 86_400_000;
const commands = {
  systemTools: vi.fn(() => ok({ ffprobe: null as string | null, libmpv: true, free_bytes: 2 * 1024 ** 3 })),
  catalogueStatus: vi.fn(() => ok({ refreshed_at: new Date(Date.now() - 10 * DAY).toISOString(), ready: true })),
  refreshCatalogue: vi.fn(() => ok(true)),
  optionalAssets: vi.fn(() => Promise.resolve({ assets: [], outstanding_bytes: 0, complete: true, running: false })),
  sourcesOverview: vi.fn(() =>
    ok({
      sources: [
        { id: "local", name: "Your files", addon_host: null, enabled: true, health: "", last_error: null },
        { id: "addon:a", name: "Example Films", addon_host: "addon.example", enabled: true, health: "Answered 2 of 2.", last_error: "timed out" },
      ],
      refused_addons: [],
    }),
  ),
  tmdbStatus: vi.fn(() => ok({ has_key: true, fetched_on: null })),
  subtitleSettings: vi.fn(() => ok({ has_key: true, used_today: 5, budget: 5, server_remaining: null })),
  torrentSettings: vi.fn(() => ok({ bind_interface: "VPN tunnel", adapters: [{ name: "VPN tunnel", connected: false }] })),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { SystemStatus, age } = await import("./SystemStatus");

describe("System status (Appendix F, I54)", () => {
  it("says what is fine, what is missing and what needs a look, each with its fix", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <SystemStatus />
      </QueryClientProvider>,
    );
    const status = screen.getByRole("region", { name: "System status" });
    const line = async (name: string) => (await within(status).findByText(name)).closest("li") as HTMLElement;

    expect(await line("FFmpeg")).toHaveTextContent(/Missing.*Install FFmpeg/);
    expect(await line("Player (libmpv)")).toHaveTextContent("Fine");
    expect(await line("Catalogue")).toHaveTextContent(/Look at this.*10 days ago/);
    expect(await line("Disk")).toHaveTextContent(/Look at this.*2 GB free/);
    expect(await line("Search by meaning")).toHaveTextContent("Fine");
    expect(await line("Example Films")).toHaveTextContent(/Look at this.*timed out/);
    expect(await line("Subtitle downloads today")).toHaveTextContent(/All 5 used/);
    expect(await line("VPN binding")).toHaveTextContent(/which is not connected/);

    fireEvent.click(within(await line("Catalogue")).getByRole("button", { name: "Check now" }));
    await waitFor(() => expect(commands.refreshCatalogue).toHaveBeenCalled());
    fireEvent.click(within(await line("Example Films")).getByRole("button", { name: "Add-ons" }));
    expect(useUi.getState().settingsSection).toBe("addons");
    fireEvent.click(within(await line("VPN binding")).getByRole("button", { name: "Network" }));
    expect(useUi.getState().settingsSection).toBe("network");
  });

  it("says a catalogue's age in days", () => {
    const now = Date.parse("2026-12-25T12:00:00Z");
    expect(age("2026-12-25T01:00:00Z", now)).toBe("today");
    expect(age("2026-12-24T06:00:00Z", now)).toBe("yesterday");
    expect(age("2026-12-15T12:00:00Z", now)).toBe("10 days ago");
  });
});
