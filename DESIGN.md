# DESIGN.md
# MigrateX — UI/UX Design Specification

> Product: MigrateX  
> Platform: Windows Desktop  
> UI Framework: Rust + egui  
> Design Direction: Enterprise Professional, Linear-inspired  
> Status: Design specification  
> Mockups: `design/mockups/` (layout and content reference; tokens come from §4)

---

## 1. Design Goals

MigrateX is a Windows application and environment migration tool. Its interface must help users understand, control, and verify migration tasks without hiding risks or making decisions on the user's behalf.

Primary goals:

- Make complex migration workflows understandable.
- Present device, package, dependency, and job status clearly.
- Give users control over migration methods and conflict resolution.
- Make warnings, permissions, and destructive actions explicit.
- Keep the interface consistent across all application areas.
- Support long-running jobs and recovery without losing context.
- Avoid decorative UI that reduces information clarity.

## 2. Confirmed Design Decisions

| Area | Decision |
|---|---|
| Visual direction | Enterprise Professional |
| Design reference | Linear-inspired |
| Primary palette | Slate Gray |
| Themes | Light, Dark, System; user can choose manually |
| Sidebar | Collapsible; expanded and icon-only states |
| Sidebar width | 240px expanded, 64px collapsed (design target) |
| Layout density | Comfortable |
| Icons | Lucide Outline |
| Typography | Modern sans-serif with Thai and English support |
| Window | Resizable; remember size and position |
| Dashboard layout | Balanced grid |
| Dashboard widgets | Fully customizable |
| Dashboard updates | Real-time |
| Widget management | Add, remove, move, resize, hide/show, reset |
| Dashboard priority | Complete Dashboard before other UI screens (UI build order only; core engine order follows `ARCHITECTURE.md` §21) |

## 3. Application Shell

The application shell is shared by all pages.

### 3.1 Main Regions

- **Sidebar:** Primary navigation and workspace sections.
- **Topbar:** Breadcrumb/page context, global search, notification access, and user-facing global actions.
- **Main content:** Current page content.
- **Global status area:** Relevant connection and active-job indicators.
- **Overlay layer:** Dialogs, drawers, menus, tooltips, and toast notifications.

### 3.2 Sidebar Navigation

Navigation groups:

1. Dashboard
2. Migration
3. Devices
4. Packages
5. Job Center
6. Notifications
7. Reports
8. Plugins
9. Settings

Rules:

- Expanded sidebar shows icon and label.
- Collapsed sidebar shows icons with tooltips.
- Remember the last expanded/collapsed state.
- Clearly indicate the active page.
- Do not use color as the only active-state indicator.
- Keep navigation stable while page content changes.

### 3.3 Topbar

Recommended elements:

- Current page title or breadcrumb.
- Global search entry point.
- Notification indicator.
- Active migration/job indicator where relevant.
- Theme selection and application-level actions where appropriate.

Avoid placing every possible action in the topbar. Page-specific actions belong in the page header or contextual menus.

## 4. Design Tokens

All UI styling should use centralized tokens. Do not scatter literal colors, spacing, or radii throughout page implementations.

### 4.1 Color Palette

#### Slate Foundation

| Token | Value |
|---|---|
| `slate-950` | `#020617` |
| `slate-900` | `#0F172A` |
| `slate-800` | `#1E293B` |
| `slate-700` | `#334155` |
| `slate-600` | `#475569` |
| `slate-500` | `#64748B` |
| `slate-400` | `#94A3B8` |
| `slate-300` | `#CBD5E1` |
| `slate-200` | `#E2E8F0` |
| `slate-100` | `#F1F5F9` |
| `slate-50` | `#F8FAFC` |

#### Semantic Colors

| Purpose | Value |
|---|---|
| Primary | `#64748B` |
| Success | `#16A34A` |
| Warning | `#D97706` |
| Error | `#DC2626` |
| Info | `#2563EB` |

#### Theme Mapping

Light theme:
- App background: `slate-50`
- Surface: `#FFFFFF`
- Elevated surface: `#FFFFFF`
- Primary text: `slate-900`
- Secondary text: `slate-600`
- Border: `slate-200`

Dark theme:
- App background: `slate-950`
- Surface: `slate-900`
- Elevated surface: `slate-800`
- Primary text: `slate-100`
- Secondary text: `slate-300`
- Caption and placeholder text: `slate-400`
- Border: `slate-800`

System theme follows the operating system preference. Users can override it manually.

Semantic colors must maintain readable contrast in both themes. Status must also have a text label or icon, not color alone.

### 4.2 Typography

Use a modern sans-serif stack with Thai and English coverage.

Preferred font approach:
- English: Inter when available.
- Thai: Noto Sans Thai when available.
- Fallback: platform/system sans-serif.

| Token | Target size |
|---|---:|
| Page title | 24px |
| Section title | 18px |
| Card title | 14px |
| Body | 14px |
| Secondary | 13px |
| Caption | 12px |
| Button | 13px |

Typography sizes are design targets. Implement with the closest readable egui text styles and account for DPI scaling.

### 4.3 Spacing

Use a 4px base scale.

| Token | Size |
|---|---:|
| `space-1` | 4px |
| `space-2` | 8px |
| `space-3` | 12px |
| `space-4` | 16px |
| `space-6` | 24px |
| `space-8` | 32px |
| `space-12` | 48px |

Design targets:
- Main content padding: 24px.
- Card padding: 16–20px.
- Topbar height: 56px.
- Card corner radius: 10px.
- Button corner radius: 7px.

### 4.4 Density and Resizing

- Default to comfortable information density.
- Avoid excessive whitespace and avoid compressing important details.
- Reflow dashboard grids as available width changes.
- Keep essential controls accessible at smaller window sizes.
- Avoid fixed widths for content areas unless needed for usability.
- Respect Windows display scaling and multi-monitor window restoration.

### 4.5 Stylesheet Tokens

The mockups' shared stylesheet `design/mockups/shared.css` is the source of truth for every value this section does not define (Q-002, answered 2026-12-08). Its CSS variable names are the token names below. Component sizes, line heights, font weights, shadows, and per-class paddings come from its class rules.

| Token | Light | Dark | Use |
|---|---|---|---|
| `surface2` | `slate-100` | `slate-800` | Hover fills, insets, segmented control track |
| `border2` | `slate-300` | `slate-700` | Input, button, and overlay borders |
| `text2` | `slate-600` | `slate-300` | Secondary text |
| `text3` | `slate-500` | `slate-400` | Captions, placeholders, table headers |
| `primary-h` | `slate-600` | `#7C8CA5` | Primary button hover |
| `on-primary` | `#FFFFFF` | `#FFFFFF` | Declared for text on primary fills; the cascade overrides it (see below, Q-007) |
| `ok` / `ok-bg` | `#15803D` / `#DCFCE7` | `#4ADE80` / success at 18% | Success badge, callout, icon |
| `warn` / `warn-bg` | `#B45309` / `#FEF3C7` | `#FBBF24` / warning at 20% | Warning badge, callout, icon |
| `err` / `err-bg` | `#B91C1C` / `#FEE2E2` | `#F87171` / error at 20% | Error badge, callout, icon |
| `inf` / `inf-bg` | `#1D4ED8` / `#DBEAFE` | `#60A5FA` / info at 22% | Info badge, callout, icon |
| `mute-bg` | `slate-100` | `slate-800` | Neutral badge |
| `shadow` | `0 1px 2px` slate-900 at 6% | none | Cards |
| `pop` | `0 12px 32px` slate-900 at 18% | `0 12px 32px` black at 55% | Menus, dialogs, drawers, toasts |
| `scrim` | slate-950 at 45% | black at 60% | Dialog and drawer backdrop |

Fixed colors in class rules: danger button hover `#B91C1C`, white text on counts and done steps, and the white switch knob.

Computed styles in the rendered mockups are the reference when they differ from a class rule (`design/fidelity/components.md`). `:is(.mx,.page) button{color:inherit;font-size:13px}` outranks single-class rules, so every button label renders 13px in the inherited color, including primary and danger buttons, whose declared white does not apply. Whether to keep that is open question Q-007.

Component sizes from the class rules include: button 32px high (small 28px), icon button 32px, input and select 32px, badge 20px, chip 26px, segmented button 26px, tab 36px, nav item 36px, pill 28px, card radius 10px, button and input radius 7px, badge radius 6px, modal radius 12px, menu and toast radius 10px, modal width 480px (large 640px), drawer width 460px.

## 5. Component System

Build reusable components before duplicating page-specific UI.

### 5.1 Buttons

Variants:
- Primary: Main action on a page.
- Secondary: Supporting action.
- Ghost: Low-emphasis action.
- Destructive: Delete, overwrite, or other dangerous action.

Rules:
- Every visible button must have a defined action.
- Show disabled states when an action is unavailable.
- Use clear action labels.
- Destructive actions require an appropriate confirmation step.

### 5.2 Cards

Use cards for:
- Dashboard widgets.
- Device summaries.
- Package summaries.
- Job summaries.
- System status groups.

Cards should have consistent padding, border, radius, title placement, and action placement.

### 5.3 Status Badges

Standard statuses:
- Pending
- Running
- Paused
- Completed
- Completed with Warnings
- Failed
- Skipped
- Unsupported
- Cancelled
- Online
- Offline
- Unverified

Use semantic color, icon where useful, and readable status text. Do not invent a successful state when verification has not passed.

### 5.4 Inputs and Selection

Reusable controls:
- Text input and search.
- Select and multi-select.
- Checkbox and radio group.
- Date/time input where needed.
- File and folder selection.
- Advanced filter controls.

Every input must provide a visible label, validation feedback, and appropriate disabled state.

### 5.5 Tables and Lists

Tables should support relevant combinations of:
- Sorting.
- Filtering.
- Search.
- Selection.
- Pagination or virtualization for large datasets.
- Empty and error states.
- Contextual row actions.

Do not add table features that do not serve the specific page.

### 5.6 Dialogs and Overlays

- Modal: focused task or important confirmation.
- Drawer: supplementary details without leaving the current page.
- Context menu: actions for a specific item.
- Tooltip: short explanation for icons or unclear controls.
- Toast: temporary event feedback.
- Notification Center: persistent notification history.

Use confirmation dialogs for high-impact actions such as overwrite, rollback, removal of trusted devices, or other irreversible operations.

### 5.7 Progress Components

Support:
- Overall job progress.
- Per-item progress.
- Indeterminate progress when percentage is unknown.
- Paused, failed, cancelled, and completed states.
- Current stage and meaningful status text.

Never display fabricated percentages or completion estimates.

## 6. Dashboard

Dashboard is the first page and must be completed before the remaining page implementations.

### 6.1 Confirmed Widgets

1. **Migration Overview**
   - Total jobs.
   - Running jobs.
   - Completed jobs.
   - Failed jobs.

2. **Connected Devices**
   - Device cards.
   - Device name and role.
   - Connection status.
   - Relevant connection details.

3. **Packages & Storage**
   - Storage overview.
   - Package list.
   - Package name, size, and creation date where available.

4. **Migration Activity**
   - Timeline ordered by event time.
   - Event description.
   - Related job/device.
   - Timestamp and status.

5. **System Status**
   - CPU usage.
   - RAM usage.
   - Disk usage.
   - Network usage.
   - MigrateX Agent status.
   - Background jobs.

6. **Quick Actions**
   - New Migration.
   - Manage Devices.
   - Package Manager.
   - View Notifications.
   - View Migration History.
   - System Diagnostics.
   - Settings.

### 6.2 Dashboard Layout and Behavior

- Use a balanced grid.
- Allow users to add, remove, move, resize, hide, and show widgets.
- Save dashboard layout automatically.
- Provide a reset-to-default action.
- Update displayed data in real time when underlying state changes.
- Reflow widgets when the window is resized.
- Preserve a useful default layout for first launch.

Real-time UI updates must be event-driven where practical. Avoid unnecessary high-frequency polling.

### 6.3 Dashboard Data Integrity

- Show unavailable metrics as unavailable, not as zero.
- Distinguish disconnected devices from devices that have not been discovered.
- Distinguish failed jobs from jobs completed with warnings.
- Show timestamps or freshness indicators where stale data could mislead.
- Do not expose secrets or sensitive file paths in summary widgets.

## 7. Page Inventory and Page Design

### 7.1 Dashboard
Overview of migration jobs, devices, packages, activity, system health, and quick actions.

### 7.2 Migration

Pages and stages:
1. New Migration.
2. Source and Destination selection.
3. Device diagnostics.
4. Source scan.
5. Application and data selection.
6. Per-item migration method selection.
7. Dependency review and approval.
8. Package configuration.
9. Backup configuration.
10. Transfer configuration.
11. Package validation.
12. Interactive migration preview.
13. Conflict resolution.
14. Final confirmation.
15. Restore progress.
16. Verification.
17. Migration results.

UX rules:
- Keep the current stage and progress visible.
- Allow users to review previous choices where safe.
- Do not silently select migration methods for the user.
- Explain compatibility limitations and unsupported items.
- Show risks and system changes before confirmation.
- Preserve source-device data; the source must remain unchanged.
- Do not imply every application can be migrated by copying files.

### 7.3 Devices

Pages:
- Device Manager.
- Device Discovery.
- Add Device / Manual Connection.
- Pairing and Authentication.
- Trusted Devices.
- Device Details.
- Device Diagnostics.

Device cards should clearly show device identity, role, connection state, and available actions. Device details should separate hardware, OS, storage, software, network, and scan snapshot information.

### 7.4 Packages

Pages:
- Package Library.
- Package Details.
- Package Import.
- Package Export.
- Package Validation.
- Backup and Restore.
- Storage Overview.

Show package identity, source, creation time, size, encryption state, validation state, and compatibility information when available.

### 7.5 Job Center

Pages:
- Active Jobs.
- Job Queue.
- Job Details.
- Job Progress.
- Recovery and Checkpoint Details.

Support pause, resume, cancel, retry, and queue management according to job state and safety rules. Explain why an action is unavailable.

### 7.6 Notifications

Pages:
- Notification Center.
- Notification Details.
- Search and Advanced Filters.
- Pinned Notifications.
- Do Not Disturb settings.

Support priority, read/unread, pinning, deduplication, manual deletion, and the configured toast behavior. DND hides eligible toast notifications but must not stop migration jobs or discard notifications.

### 7.7 Reports

Pages:
- Migration Report.
- Application Report.
- Data Report.
- Dependency Report.
- Error and Warning Report.
- Verification Report.
- Recovery Report.

Reports must use the completion states in `SPEC.md` §18 (Completed, Completed with Warnings, Failed, Skipped, Unsupported, Cancelled). Individual verification checks may also be marked Unverified.

### 7.8 Plugins

Pages:
- Plugin Marketplace / Sources.
- Installed Plugins.
- Plugin Details.
- Permissions.
- Version and Channel Management.
- Rollback.
- Resource Monitoring.
- Backup and Restore.

Show plugin publisher/source, version, permissions, resource limits, and trust/verification state. Plugin installation and updates must be explicit user-approved actions.

### 7.9 Settings

Sections:
- General.
- Appearance.
- Dashboard.
- Notifications.
- Connections.
- Security.
- Storage.
- Backup.
- Plugins.
- Diagnostics.
- About.

Settings should be grouped by purpose. Explain settings that affect security, data retention, or migration behavior.

## 8. Interaction and State Design

All interactive pages must define relevant states:

- Initial / Loading.
- Ready.
- Empty.
- Running.
- Paused.
- Completed.
- Completed with Warnings.
- Failed.
- Skipped.
- Unsupported.
- Cancelled.
- Offline / Disconnected.
- Unverified.
- Permission Required.

Rules:
- Preserve user input when a recoverable error occurs.
- Explain the cause and next available action.
- Do not silently discard selections.
- Disable unsafe actions while required validation is incomplete.
- Keep the UI responsive during long-running operations.
- Do not block the UI thread with scanning, transfer, hashing, or restore work.

## 9. Accessibility and Usability

- Support keyboard navigation for primary workflows.
- Provide visible focus states.
- Use readable contrast in both themes.
- Provide text labels for status indicators.
- Do not rely on color alone.
- Support Windows display scaling.
- Use tooltips for icon-only controls.
- Keep confirmation text specific about the action and its impact.
- Ensure important errors are understandable without requiring users to inspect raw logs.

## 10. egui Implementation Guidance

Recommended UI organization:

```text
src/
└── ui/
    ├── app.rs
    ├── theme/
    │   ├── colors.rs
    │   ├── typography.rs
    │   ├── spacing.rs
    │   └── theme.rs
    ├── components/
    │   ├── buttons/
    │   ├── cards/
    │   ├── badges/
    │   ├── inputs/
    │   ├── tables/
    │   ├── dialogs/
    │   ├── notifications/
    │   ├── progress/
    │   └── navigation/
    ├── layouts/
    │   ├── app_shell.rs
    │   ├── sidebar.rs
    │   └── topbar.rs
    └── pages/
        ├── dashboard/
        ├── migration/
        ├── devices/
        ├── packages/
        ├── jobs/
        ├── notifications/
        ├── reports/
        ├── plugins/
        └── settings/
```

Implementation principles:
- Keep UI rendering separate from migration/business logic.
- Use shared theme tokens and reusable components.
- Keep page state explicit and predictable.
- Route long-running work through background tasks and communicate results back to the UI safely.
- Avoid blocking rendering with filesystem scans, network operations, hashing, or installers.
- Handle window resizing and DPI scaling.
- Persist user preferences such as theme, sidebar state, window geometry, and dashboard layout.
- Keep persistence and migration execution outside presentation components.
- Use the project's established architecture if it differs; do not restructure the whole application solely to match this example.

## 11. UI Quality Checklist

Before considering a page complete:

- [ ] Uses shared design tokens.
- [ ] Works in Light and Dark themes.
- [ ] Layout handles window resizing.
- [ ] Typography supports Thai and English.
- [ ] Loading, empty, error, and success states are handled where relevant.
- [ ] Controls have meaningful actions.
- [ ] Keyboard focus is visible.
- [ ] Status is not communicated by color alone.
- [ ] High-impact actions have appropriate confirmation.
- [ ] Long-running work does not freeze the UI.
- [ ] No misleading placeholder data is presented as real data.
- [ ] Page behavior matches the approved migration workflow.

## 12. Design Scope and Change Control

- This document defines the shared visual and interaction direction.
- Confirmed decisions in this document must not be changed casually.
- Technical implementation details may be adapted to egui capabilities while preserving the intended UX.
- If a design change affects workflow, security, data handling, or user control, document the impact before implementing it.
- Update this document when an approved design decision changes.

---

**Core principle:** MigrateX must make migration understandable, transparent, and user-controlled. The UI should communicate what the application knows, what it is doing, what can go wrong, and what requires the user's approval.
