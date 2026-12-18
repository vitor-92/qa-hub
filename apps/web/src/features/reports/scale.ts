/** The smallest "nice" number (1, 2 or 5 times a power of ten) at or above `value`; 1 for nothing. */
export function niceMax(value: number): number {
  if (!(value > 0)) {
    return 1;
  }
  const power = 10 ** Math.floor(Math.log10(value));
  const step = [1, 2, 5, 10].find((factor) => factor * power >= value) ?? 10;
  return step * power;
}

/** Evenly spaced ticks from 0 to `max`, at most `count` intervals, whole numbers only. */
export function ticks(max: number, count = 4): number[] {
  const step = Math.max(1, niceMax(max / count));
  const values: number[] = [];
  for (let value = 0; value <= max; value += step) {
    values.push(value);
  }
  return values;
}

/** Day labels for an axis: show about `wanted` of them, always the last one. */
export function sparseLabels<T>(items: readonly T[], wanted = 6): Set<number> {
  const every = Math.max(1, Math.ceil(items.length / wanted));
  const shown = new Set<number>();
  for (let index = items.length - 1; index >= 0; index -= every) {
    shown.add(index);
  }
  return shown;
}
