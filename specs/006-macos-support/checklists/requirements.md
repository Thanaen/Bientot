# Specification Quality Checklist: macOS support

**Purpose**: Validate specification completeness and quality before planning
**Created**: 2026-12-12
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details in the user stories and requirements (crates, Apple APIs and tools are confined to `plan.md`, `research.md`, `data-model.md`, `contracts/` and `tasks.md`; the parity matrix names an API only where it is the reason for a difference)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain: none is written inline, and the owner answered the thirteen questions of `lots.md` on 2026-12-21 (`spec.md`, « Clarifications »)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified (notch and full menu bar, several displays, Spaces, full screen, Stage Manager, fast user switching, App Nap, clamshell, display sleep, dark and light menu bar, Apple silicon and Intel, translocation)
- [x] Scope is clearly bounded (sync is spec 007; the Mac App Store and Intel are out, Q2 and Q3)
- [x] Dependencies and assumptions identified (twenty-two technical assumptions, each with the task that verifies it, in `spec.md`)

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] The accounting decision is recorded (D-027) before implementation (constitution, workflow rule 2): in `docs/product-decisions.md` since 2026-12-21 (Q7, Q8)
- [x] The constitution allows a third platform: amendment 1.4.0, ratified on 2026-12-21 (Q12)
- [ ] Design and wording approved by the Designer, UX Writer and Screenshot reviewers: not started; every UI and wording task is marked **[UI]** in `tasks.md` and the proposed texts are in `contracts/copy.md`

## Platform Parity

- [x] Every feature of the Windows app has a row in the parity matrix, with a macOS column
- [x] Every « different » or « unavailable » cell says why and what the user sees
- [x] The supported macOS versions and architecture are stated with a reason (Q1, Q2)
- [x] Windows and Linux behaviour is protected by a requirement (FR-001) and a measurable criterion (SC-002)
- [ ] Every « same » cell is backed by a test or a validation step that has run: the steps exist (`quickstart.md`, **[DESKTOP]** tasks); none has run, since no macOS backend exists yet

## Notes

- Nothing in this specification was run on a Mac. The Apple behaviour it relies on comes from Apple's documentation, read on the dates of `research.md`, and from the sources of the pinned crates (GPUI, `tray-icon`, Velopack).
- Lock detection relies on notifications Apple does not document (Q8, A-7).
- The French names of System Settings panes are taken from memory and are checked by the panel against macOS 27 on the reference Mac (T027).
- Every **[DESKTOP]** check runs on the owner's MacBook, on macOS 27. macOS 15 is covered only by the `macos-15` CI runner (Q9).
- Velopack file names for `osx` are fixed by T050, which amends `contracts/packaging.md` in the same pull request.
