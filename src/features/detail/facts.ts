/** The words of a title's facts, kept apart from the page so they can be tested. */

/** "30 min", "2 h", "1 h 05". */
export function howLong(minutes: number): string {
  const [h, m] = [Math.floor(minutes / 60), minutes % 60];
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${String(m).padStart(2, "0")}`;
}

/** Each person once, with every part they play: IMDb lists an actor who also appears as themselves twice. */
export function oneEach<T extends { person_id: number; character: string | null }>(credits: T[]): T[] {
  const by = new Map<number, { first: T; parts: Set<string> }>();
  for (const c of credits) {
    const one = by.get(c.person_id) ?? { first: c, parts: new Set<string>() };
    if (c.character) one.parts.add(c.character);
    by.set(c.person_id, one);
  }
  return [...by.values()].map(({ first, parts }) => ({ ...first, character: [...parts].join(", ") || null }));
}
