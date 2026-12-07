# ADR 0001: Build the UI Shell Early

- Status: Accepted
- Date: 2026-12-07

## Context

`ARCHITECTURE.md` §21 originally placed all UI work last. `DESIGN.md` is complete and approved, and the owner wants to see and validate the UI early. Building full UI first would require real data that the core engine does not yet provide. It would also risk placing migration logic in the UI.

## Decision

Make "UI shell with fixture data" step 1, right after the Cargo project is created and before domain models. The owner chose UI first on 2026-12-07. The shell covers:

- the eframe app frame
- design tokens
- Light, Dark, and System themes
- navigation and the collapsible sidebar
- the Dashboard (`DESIGN.md` §6, `design/mockups/Dashboard.dc.html`)
- the other pages as clearly labeled placeholders

The shell reads data through application-layer traits and view DTOs backed by fixtures. Domain models (step 2) later map into those DTOs. The final step becomes "UI integration with real data and refinement".

## Alternatives

- Keep UI last. The design cannot be validated until the end.
- Build all UI first. Needs mock data everywhere, causes rework, and invites business logic in the UI.

## Consequences

- The design can be validated early. egui and theme setup risks surface early.
- Fixture data must never be presented as real data (`DESIGN.md` §11). Placeholder controls must be labeled (`UI_UX_GUIDELINES.md`).
- The UI depends only on application-layer traits and view DTOs. Real implementations replace the fixtures in step 16.
- View DTOs are defined before domain models. Step 2 may adjust them, and the UI must follow without visual change.
