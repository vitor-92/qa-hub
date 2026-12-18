/**
 * Immutable edits of an ordered list, used by the step and link editors. Each
 * returns a new array and leaves the input alone; an index out of range
 * returns an unchanged copy.
 */

/** Moves the item at `index` by `offset` places: -1 is up, 1 is down. */
export function moveItem<T>(items: readonly T[], index: number, offset: number): T[] {
  const target = index + offset;
  const next = [...items];
  if (index < 0 || index >= items.length || target < 0 || target >= items.length) {
    return next;
  }
  const [item] = next.splice(index, 1);
  next.splice(target, 0, item as T);
  return next;
}

/** Inserts `item` so that it ends up at `index` (clamped to the list). */
export function insertItem<T>(items: readonly T[], index: number, item: T): T[] {
  const next = [...items];
  next.splice(Math.max(0, Math.min(index, items.length)), 0, item);
  return next;
}

export function removeItem<T>(items: readonly T[], index: number): T[] {
  return items.filter((_item, position) => position !== index);
}

/** Replaces the item at `index` with `update(item)`. */
export function updateItem<T>(items: readonly T[], index: number, update: (item: T) => T): T[] {
  return items.map((item, position) => (position === index ? update(item) : item));
}
