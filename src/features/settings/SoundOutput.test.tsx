import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const commands = {
  audioSettings: vi.fn(() =>
    ok({
      outputs: [
        { id: "{0.0.0.00000000}.{speakers}", name: "Speakers" },
        { id: "{0.0.0.00000000}.{tv}", name: "LG TV (HDMI)" },
      ],
      device: null as string | null,
      passthrough: false,
    }),
  ),
  setAudioSettings: vi.fn(() => ok(null)),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { SoundOutput } = await import("./SoundOutput");

beforeEach(() => vi.clearAllMocks());

describe("Settings, Playback: the sound output (Appendix F, I17)", () => {
  it("lists Windows' outputs, keeps the choice and passthrough together", async () => {
    render(
      <QueryClientProvider client={new QueryClient()}>
        <SoundOutput />
      </QueryClientProvider>,
    );
    const tv = await screen.findByRole("radio", { name: "LG TV (HDMI)" });
    expect(screen.getByRole("radio", { name: "Windows' default" })).toHaveAttribute("aria-checked", "true");
    fireEvent.click(tv);
    await waitFor(() => expect(commands.setAudioSettings).toHaveBeenCalledWith("{0.0.0.00000000}.{tv}", false));
    fireEvent.click(screen.getByLabelText("Pass surround sound to a receiver"));
    await waitFor(() => expect(commands.setAudioSettings).toHaveBeenLastCalledWith("{0.0.0.00000000}.{tv}", true));
  });
});
