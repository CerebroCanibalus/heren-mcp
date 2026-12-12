## Summary

<!-- What changes and why, in 2-4 lines. -->

## Type

- [ ] Bug fix
- [ ] Feature (worker-first surface, handler, workflow)
- [ ] Docs / repo hygiene
- [ ] Refactor without behavior change

## Validation

- [ ] `scripts/validate_plugin.bat` passes (graph compile + GDScript suite) — required for any `.gd` change
- [ ] `cargo test -p heren-server` passes — required for Rust changes
- [ ] Probe over stdio checked when the MCP surface changes (`initialize`, `tools/list`)
- [ ] No secrets, credentials or absolute user paths introduced

## Notes

<!-- Anything reviewers should know: risks, follow-ups, screenshots/recordings for visual changes. -->
