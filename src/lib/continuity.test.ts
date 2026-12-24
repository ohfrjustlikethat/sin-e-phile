import { beforeEach, describe, expect, it } from "vitest";
import { endSession, forgetFilm, recordPlaying, startSession } from "./continuity";

describe("seamless resume (ADR-0044, E12)", () => {
  beforeEach(() => localStorage.clear());

  it("a first launch is not a crash and has nothing to offer", () => {
    expect(startSession()).toEqual({ crashed: false, film: null });
  });

  it("a run that closed cleanly is not a crash; the film it was playing is offered", () => {
    startSession();
    recordPlaying({ mediaItemId: 7, title: "Sunrise" });
    endSession();
    expect(startSession()).toEqual({ crashed: false, film: { mediaItemId: 7, title: "Sunrise" } });
  });

  it("a run that never closed was a crash, and says so with the film it was playing", () => {
    startSession();
    recordPlaying({ mediaItemId: 7, title: "Sunrise" });
    // No endSession: the process died.
    expect(startSession()).toEqual({ crashed: true, film: { mediaItemId: 7, title: "Sunrise" } });
  });

  it("a film that stopped, or an offer taken or declined, is not offered again", () => {
    startSession();
    recordPlaying({ mediaItemId: 7, title: "Sunrise" });
    recordPlaying(null);
    endSession();
    expect(startSession().film).toBeNull();
    recordPlaying({ mediaItemId: 8, title: "Häxan" });
    forgetFilm();
    endSession();
    expect(startSession().film).toBeNull();
  });

  it("garbage in storage is nothing, not a failure", () => {
    localStorage.setItem("sin-e-phile.session", "{not json");
    expect(startSession()).toEqual({ crashed: false, film: null });
  });
});
