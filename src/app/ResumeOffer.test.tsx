import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { useUi } from "@/lib/store";
import { ResumeOffer } from "./ResumeOffer";

const FILM = { mediaItemId: 7, title: "Sunrise" };
const offer = () => screen.queryByRole("region", { name: "Pick up where you left off" });

describe("the film that was playing when the app closed", () => {
  beforeEach(() => useUi.getState().stopPlaying());

  it("is offered once, and goes when it is declined", () => {
    render(<ResumeOffer film={FILM} />);
    expect(offer()).toHaveTextContent("You were watching Sunrise when the app closed.");
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(offer()).toBeNull();
  });

  it("goes for good once anything has been played", () => {
    render(<ResumeOffer film={FILM} />);
    act(() => useUi.getState().play({ mediaItemId: 7, title: "Sunrise" } as Parameters<ReturnType<typeof useUi.getState>["play"]>[0]));
    act(() => useUi.getState().stopPlaying());
    expect(offer()).toBeNull();
  });
});
