// Context menus (right click, or Shift+F10 / the Menu key on a focused item).

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";

/** An item that runs something, a submenu (opened by a click, hovering, or the right arrow key), or a line between groups. */
export type MenuItem = { label: string; run: () => void; disabled?: boolean } | { label: string; items: MenuItem[] } | "separator";

const open = signal<{ x: number; y: number; items: MenuItem[]; label: string } | null>(null);

/** Shows a context menu at the pointer (or at an element, for the keyboard). */
export function showContextMenu(e: MouseEvent | KeyboardEvent, label: string, items: MenuItem[]) {
  e.preventDefault();
  e.stopPropagation();
  let x: number, y: number;
  if ("clientX" in e && (e.clientX || e.clientY)) { x = e.clientX; y = e.clientY; }
  else {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    x = r.left + 8; y = r.bottom;
  }
  open.value = { x, y, items, label };
}

/** The menu on the screen, if any: its name and items. */
export function menuShown(): { label: string; items: MenuItem[] } | null {
  return open.value;
}

/** Whether a key event asks for the context menu. */
export function isMenuKey(e: KeyboardEvent): boolean {
  return e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey);
}

export function ContextMenu() {
  const m = open.value;
  const ref = useRef<HTMLUListElement>(null);
  const [sub, setSub] = useState<number | null>(null);
  useEffect(() => {
    setSub(null);
    if (!m) return;
    const first = ref.current?.querySelector<HTMLButtonElement>("button:not([disabled])");
    first?.focus();
    const close = (e: Event) => { if (!ref.current?.contains(e.target as Node)) open.value = null; };
    window.addEventListener("pointerdown", close, true);
    window.addEventListener("blur", () => { open.value = null; }, { once: true });
    return () => window.removeEventListener("pointerdown", close, true);
  }, [m]);
  if (!m) return null;
  // Keep the menu on screen.
  const x = Math.min(m.x, window.innerWidth - 240);
  const y = Math.min(m.y, window.innerHeight - 30 * m.items.length - 10);
  const onKey = (e: KeyboardEvent) => {
    const buttons = [...(ref.current?.querySelectorAll<HTMLButtonElement>("button:not([disabled])") ?? [])];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") { e.preventDefault(); open.value = null; }
    if (e.key === "ArrowDown") { e.preventDefault(); buttons[(i + 1) % buttons.length]?.focus(); }
    if (e.key === "ArrowUp") { e.preventDefault(); buttons[(i - 1 + buttons.length) % buttons.length]?.focus(); }
    const at = (document.activeElement as HTMLElement | null)?.closest("li[data-sub]");
    if (e.key === "ArrowRight" && at && !at.querySelector(".submenu")) {
      e.preventDefault();
      setSub(Number(at.getAttribute("data-sub")));
      setTimeout(() => at.querySelector<HTMLButtonElement>(".submenu button")?.focus(), 0);
    }
    if (e.key === "ArrowLeft" && sub !== null) {
      e.preventDefault();
      const parent = ref.current?.querySelector<HTMLButtonElement>(`li[data-sub="${sub}"] > button`);
      setSub(null);
      parent?.focus();
    }
  };
  const item = (it: MenuItem, i: number) => {
    if (it === "separator") return <li role="separator" class="sep" />;
    if ("items" in it) {
      return (
        <li role="none" class="has-sub" data-sub={i} onMouseEnter={() => setSub(i)}>
          <button role="menuitem" aria-haspopup="menu" aria-expanded={sub === i} onClick={() => setSub(sub === i ? null : i)}>{it.label} <span aria-hidden="true">{"\u25B8"}</span></button>
          {sub === i && (
            <ul class="context-menu submenu" role="menu" aria-label={it.label}>
              {it.items.map((s) => s === "separator" || "items" in s ? null
                : <li role="none"><button role="menuitem" disabled={s.disabled} onClick={() => { open.value = null; s.run(); }}>{s.label}</button></li>)}
            </ul>
          )}
        </li>
      );
    }
    return <li role="none" onMouseEnter={() => setSub(null)}><button role="menuitem" disabled={it.disabled} onClick={() => { open.value = null; it.run(); }}>{it.label}</button></li>;
  };
  return (
    <ul class="context-menu" role="menu" aria-label={m.label} ref={ref} style={{ left: `${x}px`, top: `${Math.max(4, y)}px` }} onKeyDown={onKey}>
      {m.items.map(item)}
    </ul>
  );
}
