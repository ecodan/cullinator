# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

## Notes for Claude Code
- Do not commit unless the project owner asks.
- Use `cull serve` plus Playwright to check UI changes; the desktop window cannot be screenshotted from here.
- Feature status: Stage 1 (cull viewer), the Assistant, Import, Organize and Quick edits are built. 1.1 adds HEIC, DNG and Live Photos (synthetic test files only so far). The Assistant has been tried with real models via the CLI; Import has been tested with synthetic cards and folder copies, not a real card reader; Organize has been tried on a test folder, not yet on a real archive.
- UI mocks (early, partly outdated): https://claude.ai/artifact/8Ef1EtyPR8h6cowmDdMEY3
