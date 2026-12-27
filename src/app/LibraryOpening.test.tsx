import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Answer = { status: "ok"; data: null } | { status: "error"; error: string };
let answer: (a: Answer) => void = () => {};
const commands = { libraryOpen: vi.fn(() => new Promise<Answer>((r) => (answer = r))) };
vi.mock("@/lib/ipc", () => ({ commands }));
const { LibraryOpening } = await import("./LibraryOpening");

const shell = window as unknown as { __TAURI_INTERNALS__?: object };

describe("the library being opened (Phase 27)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    shell.__TAURI_INTERNALS__ = {};
    commands.libraryOpen.mockClear();
  });
  afterEach(() => {
    vi.useRealTimers();
    delete shell.__TAURI_INTERNALS__;
  });
  const after = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

  it("says nothing when it opens at once, as it nearly always does", async () => {
    render(<LibraryOpening />);
    await act(async () => answer({ status: "ok", data: null }));
    await after(10_000);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says it is being got ready when that takes longer than a moment, and stops once it is", async () => {
    render(<LibraryOpening />);
    await after(1000);
    expect(screen.queryByRole("status")).toBeNull();
    await after(1000);
    expect(screen.getByRole("status")).toHaveTextContent("Getting your library ready.");
    await act(async () => answer({ status: "ok", data: null }));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says why when it cannot be opened, as a sentence, and what to do", async () => {
    render(<LibraryOpening />);
    await act(async () => answer({ status: "error", error: "database: the disk is full" }));
    expect(screen.getByRole("status")).toHaveTextContent(
      "Your library could not be opened. Database: the disk is full. Close any other copy of sin·e·phile, then start it again.",
    );
    await after(10_000);
    expect(screen.getByRole("status")).not.toHaveTextContent("Getting your library ready");
  });

  it("asks nothing outside the app", () => {
    delete shell.__TAURI_INTERNALS__;
    render(<LibraryOpening />);
    expect(commands.libraryOpen).not.toHaveBeenCalled();
  });
});
