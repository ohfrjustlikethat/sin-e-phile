import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PosterCard } from "./PosterCard";

describe("PosterCard's typographic card (I76, ADR-0058)", () => {
  it("takes its kind's flat tone, and says a series or an anime in words", () => {
    render(<PosterCard film={{ id: "1", title: "Twin Peaks", year: 1990, director: "David Lynch", kind: "series" }} />);
    const card = document.querySelector("[data-kind='series']") as HTMLElement;
    expect(card.style.backgroundColor).toBe("var(--tone-series)");
    expect(screen.getByText("series")).toBeInTheDocument();
  });

  it("a film takes the film tone and needs no mark; a card of no known kind keeps the surface", () => {
    const { unmount } = render(<PosterCard film={{ id: "2", title: "Heat", year: 1995, director: "Michael Mann", kind: "film" }} />);
    expect((document.querySelector("[data-kind='film']") as HTMLElement).style.backgroundColor).toBe("var(--tone-film)");
    expect(screen.queryByText("film")).toBeNull();
    unmount();
    render(<PosterCard film={{ id: "3", title: "Sunrise", year: 1927, director: "" }} />);
    expect(document.querySelector("[data-kind]")).toBeNull();
  });
});
