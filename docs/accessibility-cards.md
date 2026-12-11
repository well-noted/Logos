# Accessible learning cards

On the launcher's Learn ABM list, each unit button is named by its title alone
(`aria-labelledby`) and described by its short text and its time or progress status
(`aria-describedby`). A button takes its accessible name from everything inside it, so without
the explicit name a screen reader would read the description twice. The list's own paragraph
describes the whole section the same way. A unit with no time or progress shows no status text:
the status is not invented, so a unit that is disabled is never labeled "Available".

The walkthrough step card is unchanged: it already is a dialog named by its step title
(`role="dialog"`, `aria-labelledby="tour-step-title"`), and its heading stays where it was in the
card. Moving focus after Leave or Escape is not part of this change.

`app/tests/accessibility.test.ts` checks that every id these attributes name is defined in the
launcher. It reads the source, since the app's tests run without a DOM.
