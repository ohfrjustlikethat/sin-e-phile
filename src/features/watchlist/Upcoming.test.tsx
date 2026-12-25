import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { useUi } from "@/lib/store";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const show = (id: number, title: string) => ({ id, title, year: 2024, made_by: null, runtime_minutes: 24, note: null, progress: null, is_show: true, kind: "anime" as const });
let followed = false;
const commands = {
  upcoming: vi.fn(() =>
    ok({
      next: [{ card: show(21, "Frieren"), episode: 12, airs_at: 1_798_212_600 }],
      new: [{ card: show(22, "Twin Peaks"), label: "S3 E5" }],
    }),
  ),
  showFollowed: vi.fn(() => ok(followed)),
  followShow: vi.fn((_id: number, on: boolean) => {
    followed = on;
    return ok(null);
  }),
};
vi.mock("@/lib/ipc", () => ({ commands }));
const { Upcoming, airsWhen } = await import("./Upcoming");
const { FollowAction } = await import("@/features/detail/FollowAction");

function withClient(node: React.ReactNode) {
  return render(<QueryClientProvider client={new QueryClient()}>{node}</QueryClientProvider>);
}

describe("Upcoming and Follow (Appendix F, I47)", () => {
  it("lists the next airings with their day and time in the viewer's words, and this month's new episodes", async () => {
    withClient(<Upcoming />);
    expect(await screen.findByRole("button", { name: "Frieren" })).toBeInTheDocument();
    expect(screen.getByText(airsWhen(1_798_212_600))).toBeInTheDocument();
    expect(screen.getByText("Episode 12")).toBeInTheDocument();
    expect(screen.getByText("S3 E5")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Twin Peaks" }));
    expect(useUi.getState().detail).toBe(22);
  });

  it("Follow follows, and says so", async () => {
    followed = false;
    withClient(<FollowAction id={21} />);
    const follow = await screen.findByRole("button", { name: "Follow" });
    await waitFor(() => expect(follow).not.toBeDisabled());
    fireEvent.click(follow);
    await waitFor(() => expect(commands.followShow).toHaveBeenCalledWith(21, true));
    expect(await screen.findByRole("button", { name: "Following" })).toHaveAttribute("aria-pressed", "true");
  });
});
