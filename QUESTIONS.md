# Open Questions

Questions the autonomous loop could not decide alone (`AUTONOMOUS_MODE.md` §4).

To answer: write your decision under `Answer:` and leave the entry where it is. The next iteration applies the answer and moves the entry to `Resolved`.

## Open

### Q-002 — Use the recovered mockup stylesheet for values DESIGN.md does not define?

- Raised: 2026-12-08
- Trigger: §4.4 (documents conflict, approved decision unclear)
- Blocks: roadmap item 1, slices "Shared components", "`Main.dc.html` shell", "`Dashboard.dc.html`", "Remaining pages as placeholders".
- Context: The mockups' shared stylesheet (`/_blob/481e2c95…`, `design/UI_PORT_PROMPT.md` gap 1) still exists as an asset of the owner's canvas artifact "MigrateX Desktop UI". It is now saved as `design/mockups/shared.css`, byte-identical (SHA-256 `1221b11c…ab55a3`). It defines every class the mockups use. Two rules disagree about it. `design/UI_PORT_PROMPT.md` asks for an exact match with the mockups. `design/mockups/README.md` says to take colors, spacing, radii, and type from `DESIGN.md` §4 and not to copy values from the mockups.
- Conflict with `DESIGN.md` §4.1: in the Dark theme, secondary text is `slate-400` (#94A3B8) in DESIGN.md. In the stylesheet, `--text2` (secondary text) is `slate-300` (#CBD5E1), and `slate-400` is `--text3` (captions, placeholders). Light theme and all other DESIGN.md colors match.
- Values only in the stylesheet: `--surface2`, `--border2`, `--text3`, `--primary-h`, `--on-primary`, status foreground and background pairs (`--ok`/`--ok-bg`, `--warn`, `--err`, `--inf`, `--mute-bg`), shadows and scrim, line heights and font weights, and component sizes (button 32px high, small button 28px, badge 20px, modal radius 12px, menu radius 10px, and others).
- Question: (a) May the stylesheet be the source of truth for values DESIGN.md does not define, with DESIGN.md §4 updated to list them? (b) Dark secondary text: follow the stylesheet (`slate-300`, with `slate-400` for captions) or DESIGN.md (`slate-400`)?
- Recommendation: (a) yes; (b) follow the stylesheet, since it is what the approved mockups show, and update DESIGN.md §4.1 to match.
- Answer:

## Resolved

### Q-001 — Git remote for push

- Raised: 2026-12-07
- Trigger: §4.6 (adding a remote)
- Question: The repository has no remote. Which remote URL should `main` push to?
- Answer: `https://github.com/Piya-Boy/MigrateX.git` (public). Added as `origin` on 2026-12-07.
