import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const commands = { systemPower: vi.fn(() => Promise.resolve({ status: "ok" as const, data: null })) };
vi.mock("@/lib/ipc", () => ({ commands }));
const { SystemMenu, openSystemMenu, closeSystemMenu } = await import("./SystemMenu");
const { useUi } = await import("@/lib/store");

describe("the pad's system menu (Appendix F, I64)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("offers Switch profile only with two or more profiles", () => {
    const { unmount } = render(<SystemMenu profiles={1} />);
    act(() => void openSystemMenu());
    expect(screen.queryByRole("button", { name: "Switch profile" })).toBeNull();
    expect(screen.getByRole("button", { name: "Settings" })).toHaveFocus();
    unmount();
    render(<SystemMenu profiles={2} />);
    act(() => void openSystemMenu());
    expect(screen.getByRole("button", { name: "Switch profile" })).toHaveFocus();
  });

  it("sleeps the PC, exits, or opens Settings", async () => {
    render(<SystemMenu profiles={1} />);
    act(() => void openSystemMenu());
    fireEvent.click(screen.getByRole("button", { name: "Sleep the PC" }));
    await waitFor(() => expect(commands.systemPower).toHaveBeenCalledWith("sleep"));
    expect(screen.queryByRole("dialog")).toBeNull();
    act(() => void openSystemMenu());
    fireEvent.click(screen.getByRole("button", { name: "Exit sin·e·phile" }));
    await waitFor(() => expect(commands.systemPower).toHaveBeenCalledWith("exit"));
    act(() => void openSystemMenu());
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(useUi.getState().settingsOpen).toBe(true);
  });

  it("shuts down only once confirmed; B on the confirmation goes back to the menu, then closes it", async () => {
    render(<SystemMenu profiles={1} />);
    act(() => void openSystemMenu());
    fireEvent.click(screen.getByRole("button", { name: "Shut down the PC…" }));
    expect(commands.systemPower).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Shut down the PC" })).toBeInTheDocument();
    act(() => void closeSystemMenu());
    expect(screen.getByRole("dialog", { name: "System" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Shut down the PC…" }));
    fireEvent.click(screen.getByRole("button", { name: "Shut down" }));
    await waitFor(() => expect(commands.systemPower).toHaveBeenCalledWith("shutdown"));
    act(() => void openSystemMenu());
    let closed = false;
    act(() => {
      closed = closeSystemMenu();
    });
    expect(closed).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(closeSystemMenu()).toBe(false);
  });
});
