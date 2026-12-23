# Settings (`Settings.dc.html`)

Measured 2026-12-22 with `board_probe.py Settings.dc.html 1176`, one `ui.setTab` per section (the 1152px page, Light), Edge 159.0.4402.72. Tests: `src/ui/pages/settings.rs`, `settings_sections_match_edge`.

| Region | Result |
|---|---|
| Header, section nav, all eleven sections | Matches |
| Narrow page (672): the General section's filled and bordered boxes, by script (`README.md`) | Match. |
| Narrow page (672): the other sections, by script (`README.md`) | Match. In Dashboard the eight unmatched boxes are the widget rows' top borders, which the app draws as lines, at both widths |
| Narrow page (672): dialogs | Not measured |
| Dark theme: the theme picks colors only (`README.md`) | Same layout |
| Screenshots, Light and Dark | Pending |

Fixed by this measurement:

- The section nav sat 10px low.
- Switch rows had the switch on the right and were 16px short.
- The theme `.seg` did not fill its column, the agent mode titles were not bold, and the Dashboard card head, About card and cache caption differed.

Behaviour, found on the way:

- The Dashboard section's "Quick Actions", "Migration Activity" and "System Status" rows each showed and switched a different widget.
- A click anywhere on a switch row flips it, as on the mockup's `<label>`, without a Tab stop of its own.

Deviation: About shows the app's version, not the mockup's "0.9.2".

- 2026-12-22, color comparison (`README.md`): the section nav's labels and icons were `text2`; Edge paints them `text` (`button{color:inherit}`). Fixed; Light and Dark match.
