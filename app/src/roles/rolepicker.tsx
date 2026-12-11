// "Which describe you? Pick as many as apply": the roles, as cards to tick, in the
// first-launch setup and in Settings › Roles and walkthroughs.

import { Icon } from "../icons";
import { ROLES, type Role } from "./roles";

export function RolePicker({ roles, onChange, labelledBy }: { roles: Role[]; onChange: (roles: Role[]) => void; labelledBy?: string }) {
  return (
    <div class="wt-choices" role="group" aria-labelledby={labelledBy} data-tour="roles.picker">
      {ROLES.map((r) => {
        const on = roles.includes(r.id);
        return (
          <button role="checkbox" aria-checked={on} class={"wt-choice" + (on ? " selected" : "")}
            onClick={() => onChange(on ? roles.filter((x) => x !== r.id) : [...roles, r.id])}>
            <strong>{on ? <Icon name="check" /> : null} {r.name}</strong>
            <span>{r.desc}</span>
          </button>
        );
      })}
    </div>
  );
}
