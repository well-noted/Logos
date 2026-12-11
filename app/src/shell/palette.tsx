// The command palette: every action, searchable by name.

import { useEffect, useRef, useState } from "preact/hooks";
import { cmdTitle, menuName, reachableCommands, runCommand, type Command } from "../commands";
import { extensionCommands } from "../engine/extensions";
import { paletteOpen } from "../state";
import { $t } from "../i18n";

export function Palette() {
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  // A submenu's entries are listed one by one: "File: Open Recent: Dust-Bowl.nlogox".
  // Every command, whatever the roles: the palette is how a tool kept out of the menus is reached.
  const all = [...reachableCommands(), ...extensionCommands.value].flatMap((c): Command[] => c.items
    ? c.items().map((it, i) => ({ id: `${c.id}-${i}`, title: `${c.title}: ${it.title}`, menu: c.menu, run: it.run }))
    : [c]);
  const list = all.filter((c) => words.every((w) => `${c.menu} ${menuName(c.menu)} ${c.title} ${cmdTitle(c)} ${c.keywords ?? ""}`.toLowerCase().includes(w)));
  const close = () => { paletteOpen.value = false; };
  const choose = (i: number) => {
    const c = list[i];
    if (!c) return;
    close();
    runCommand(c);
  };
  return (
    <div class="overlay" onClick={close}>
      <div class="palette" role="dialog" aria-label={$t("palette.commands")} onClick={(e) => e.stopPropagation()}>
        <input ref={input} type="text" value={q} placeholder={$t("palette.type_a_command")} aria-label={$t("palette.search_commands")}
          aria-controls="palette-list" aria-activedescendant={list[sel] ? `cmd-${list[sel].id}` : undefined}
          onInput={(e) => { setQ((e.target as HTMLInputElement).value); setSel(0); }}
          onKeyDown={(e) => {
            if (e.key === "Escape") close();
            if (e.key === "ArrowDown") { setSel(Math.min(sel + 1, list.length - 1)); e.preventDefault(); }
            if (e.key === "ArrowUp") { setSel(Math.max(sel - 1, 0)); e.preventDefault(); }
            // Without preventDefault, the Enter would reach an editor the command focuses.
            if (e.key === "Enter") { e.preventDefault(); choose(sel); }
          }} />
        <ul id="palette-list" role="listbox">
          {list.map((c, i) => {
            const disabled = c.enabled ? !c.enabled() : false;
            return (
              <li id={`cmd-${c.id}`} role="option" aria-selected={i === sel} aria-disabled={disabled} title={disabled ? c.tip : undefined}
                style={disabled ? "opacity: 0.5" : undefined} onClick={() => choose(i)} onMouseEnter={() => setSel(i)}>
                <span><span class="muted">{menuName(c.menu)}: </span>{cmdTitle(c)}</span>
                {c.key && <span class="kbd">{c.key}</span>}
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
