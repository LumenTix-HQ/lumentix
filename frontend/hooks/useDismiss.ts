import { RefObject, useEffect } from 'react';

/** Closes a dropdown on Escape, outside click, or when focus leaves it. */
export function useDismiss(ref: RefObject<HTMLElement>, open: boolean, close: () => void) {
  useEffect(() => {
    const node = ref.current;
    if (!open || !node) return;
    const outside = (e: Event) => {
      if (!node.contains(e.target as Node)) close();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      close();
      node.querySelector<HTMLElement>('[aria-expanded]')?.focus();
    };
    node.addEventListener('keydown', onKey);
    document.addEventListener('mousedown', outside);
    document.addEventListener('focusin', outside);
    return () => {
      node.removeEventListener('keydown', onKey);
      document.removeEventListener('mousedown', outside);
      document.removeEventListener('focusin', outside);
    };
  }, [ref, open, close]);
}
