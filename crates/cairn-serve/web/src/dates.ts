// Dates as the API sends them: texts in the form YYYY-MM-DD. The server
// decides the date of today, so these helpers only count and format.

const DAY_MS = 24 * 60 * 60 * 1000;
const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const MONTHS = [
  "Jan", "Feb", "Mar", "Apr", "May", "Jun",
  "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
] as const;
const LONG_WEEKDAYS = [
  "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
] as const;
const LONG_MONTHS = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
] as const;

export { WEEKDAYS };

/** Returns the days since 1970-01-01 of a date. */
function dayNumber(date: string): number {
  const [year, month, day] = date.split("-").map(Number);
  return Math.round(Date.UTC(year ?? 1970, (month ?? 1) - 1, day ?? 1) / DAY_MS);
}

/** Returns the date of a day number. */
function fromDayNumber(days: number): string {
  return new Date(days * DAY_MS).toISOString().slice(0, 10);
}

/** Returns the number of days from `from` to `to`. */
export function daysBetween(from: string, to: string): number {
  return dayNumber(to) - dayNumber(from);
}

export function addDays(date: string, days: number): string {
  return fromDayNumber(dayNumber(date) + days);
}

/** Returns the Monday of the week of a date. */
export function weekStart(date: string): string {
  return addDays(date, -weekdayIndex(date));
}

/** Returns the position of the day in its week, with Monday 0. */
export function weekdayIndex(date: string): number {
  // 1970-01-01 was a Thursday, position 3.
  return (((dayNumber(date) + 3) % 7) + 7) % 7;
}

/** Returns the number of the day in its month. */
export function dayOfMonth(date: string): number {
  return Number(date.slice(8, 10));
}

/** Returns a date as `Fri 27 Nov`. */
export function shortDate(date: string): string {
  const month = Number(date.slice(5, 7)) - 1;
  return `${WEEKDAYS[weekdayIndex(date)]} ${dayOfMonth(date)} ${MONTHS[month]}`;
}

/** Returns a date as `Friday 27 November 2026`. */
export function longDate(date: string): string {
  const month = Number(date.slice(5, 7)) - 1;
  return `${LONG_WEEKDAYS[weekdayIndex(date)]} ${dayOfMonth(date)} ${LONG_MONTHS[month]} ${date.slice(0, 4)}`;
}

/** Returns how far a date is from today, such as `in 4 days` or `yesterday`. */
export function relative(date: string, today: string): string {
  const days = daysBetween(today, date);
  if (days === 0) {
    return "today";
  }
  if (days === 1) {
    return "tomorrow";
  }
  if (days === -1) {
    return "yesterday";
  }
  return days > 0 ? `in ${days} days` : `${-days} days ago`;
}
