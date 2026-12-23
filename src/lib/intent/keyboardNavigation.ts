export type GraphNavigationKey = 'Enter' | 'Backspace' | 'ArrowUp' | 'ArrowDown' | 'ArrowLeft' | 'ArrowRight';

export function isGraphNavigationKey(key: string): key is GraphNavigationKey {
  return ['Enter', 'Backspace', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(key);
}

/** Up/left move backward; down/right move forward, wrapping within this level. */
export function adjacentSelection(ids: readonly string[], selectedId: string | null, key: GraphNavigationKey): string | null {
  if (!ids.length || key === 'Enter' || key === 'Backspace') return null;
  const index = selectedId ? ids.indexOf(selectedId) : -1;
  if (index < 0) return ids[0];
  const direction = key === 'ArrowUp' || key === 'ArrowLeft' ? -1 : 1;
  return ids[(index + direction + ids.length) % ids.length];
}

export type SymbolNavigationAction =
  | { kind: 'expand' | 'collapse' | 'stay' }
  | { kind: 'select'; id: string };

/** A null result lets the file/directory scene handle the key at its own level. */
export function symbolNavigation(
  key: GraphNavigationKey,
  expanded: boolean,
  selectedId: string | null,
  symbolIds: readonly string[],
): SymbolNavigationAction | null {
  if (key === 'Backspace') return expanded ? { kind: 'collapse' } : null;
  if (key === 'Enter') {
    if (!expanded) return { kind: 'expand' };
    return selectedId || !symbolIds.length ? { kind: 'stay' } : { kind: 'select', id: symbolIds[0] };
  }
  if (!selectedId) return null;
  const id = adjacentSelection(symbolIds, selectedId, key);
  return id ? { kind: 'select', id } : { kind: 'stay' };
}
