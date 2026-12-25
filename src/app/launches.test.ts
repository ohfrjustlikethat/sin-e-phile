import { beforeEach, describe, expect, it, vi } from "vitest";

const commands = {
  addLibraryFolder: vi.fn(() => Promise.resolve({ status: "ok" as const, data: 3 })),
  openLink: vi.fn(() =>
    Promise.resolve({ status: "ok" as const, data: { url: "http://127.0.0.1:5000/t/abc-0", title: "a test download" } }),
  ),
};
const toasts: string[] = [];
vi.mock("@/lib/ipc", () => ({ commands }));
vi.mock("@/lib/toast", () => ({ toast: (t: string) => toasts.push(t) }));
const surprised = vi.fn();
vi.mock("@/features/home/surprise", () => ({ surpriseMe: () => surprised() }));
const { useUi } = await import("@/lib/store");
const { folderOf, handleLaunch } = await import("./launches");

beforeEach(() => {
  vi.clearAllMocks();
  toasts.length = 0;
});

describe("a launch from Windows (ADR-0060)", () => {
  it("plays a file from Explorer", async () => {
    const play = vi.fn();
    await handleLaunch({ kind: "play", target: "D:\\Films\\Ordet (1955).mkv" }, play);
    expect(play).toHaveBeenCalledWith({
      target: "D:\\Films\\Ordet (1955).mkv",
      title: "Ordet (1955)",
      mediaItemId: null,
      start: null,
    });
  });

  it("adds a file's folder to the library, and says which", async () => {
    await handleLaunch({ kind: "add", target: "D:\\Films\\Tabu\\Tabu.mp4" }, vi.fn());
    expect(commands.addLibraryFolder).toHaveBeenCalledWith("D:\\Films\\Tabu");
    expect(toasts[0]).toMatch(/^Added D:\\Films\\Tabu to your library/);
  });

  it("resolves a magnet link and plays what it serves (E3)", async () => {
    const play = vi.fn();
    await handleLaunch({ kind: "link", target: "magnet:?dn=a-test-download" }, play);
    expect(toasts[0]).toMatch(/^Opening the link/);
    expect(commands.openLink).toHaveBeenCalledWith("magnet:?dn=a-test-download");
    expect(play).toHaveBeenCalledWith({
      target: "http://127.0.0.1:5000/t/abc-0",
      title: "a test download",
      mediaItemId: null,
      start: null,
    });
  });

  it("a link that cannot be opened says so", async () => {
    commands.openLink.mockResolvedValueOnce({ status: "error", error: "no peers answered" } as never);
    const play = vi.fn();
    await handleLaunch({ kind: "link", target: "magnet:?dn=x" }, play);
    expect(play).not.toHaveBeenCalled();
    expect(toasts.at(-1)).toBe("That link could not be opened: no peers answered");
  });

  it("the jump list's entries open a title, Search, Surprise me and Downloads", async () => {
    await handleLaunch({ kind: "resume", target: "42" }, vi.fn());
    expect(useUi.getState().detail).toBe(42);
    await handleLaunch({ kind: "search", target: "" }, vi.fn());
    expect(useUi.getState().tab).toBe("search");
    await handleLaunch({ kind: "downloads", target: "" }, vi.fn());
    expect(useUi.getState().downloadsOpen).toBe(true);
    await handleLaunch({ kind: "surprise", target: "" }, vi.fn());
    expect(surprised).toHaveBeenCalled();
  });

  it("finds the folder with either slash", () => {
    expect(folderOf("D:\\a\\b.mkv")).toBe("D:\\a");
    expect(folderOf("D:/a/b.mkv")).toBe("D:/a");
  });
});
