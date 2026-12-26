import { useEffect, useState } from "react";

/** Times in the guide are seconds since 1970; people read their own clock. */
const clock = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: "long" });
const date = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short" });

export const time = (at: number) => clock.format(new Date(at * 1000));
export const span = (p: { start: number; stop: number }) => `${time(p.start)} to ${time(p.stop)}`;

const midnight = (at: number) => new Date(new Date(at * 1000).setHours(0, 0, 0, 0)).getTime() / 1000;
/** The days between two moments by the calendar: 1 is tomorrow. */
const daysOn = (at: number, now: number) => Math.round((midnight(at) - midnight(now)) / 86_400);

/** "Today", "Tomorrow", "Saturday", "Sat, 9 Jan". */
export function day(at: number, now: number): string {
  const days = daysOn(at, now);
  if (days === 0) return "Today";
  if (days === 1) return "Tomorrow";
  if (days === -1) return "Yesterday";
  return days > 1 && days < 7 ? weekday.format(new Date(at * 1000)) : date.format(new Date(at * 1000));
}

/** "20:00 to 21:30", with the day when it is not today. */
export function when(p: { start: number; stop: number }, now: number): string {
  return daysOn(p.start, now) === 0 ? span(p) : `${day(p.start, now)}, ${span(p)}`;
}

/** A length in words: "45 min", "2 h", "1 h 30". */
export function long(seconds: number): string {
  const m = Math.max(1, Math.round(seconds / 60));
  if (m < 60) return `${m} min`;
  return m % 60 === 0 ? `${m / 60} h` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")}`;
}

/** The time now in seconds, looked at every `every` seconds. */
export function useNow(every = 20): number {
  const [now, setNow] = useState(() => Date.now() / 1000);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now() / 1000), every * 1000);
    return () => window.clearInterval(t);
  }, [every]);
  return now;
}
