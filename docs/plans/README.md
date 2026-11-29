# Pre-Commit Work Notes

Use this directory only for notes about substantial work being prepared for commit. Record the main changes and reasoning as they stand before the commit; do not copy architecture, API contracts, coding standards, or other maintained documentation here.

A note should be concise and task-specific:

```markdown
# Work Note: <short task name>

## Goal
<What needs to change>

## Main Changes
<Expected or completed changes, at the time of writing>

## Reasoning
<Important decisions and alternatives considered>

## Validation
<Checks to run or results before commit>
```

Keep each note scoped to its associated work. If retained after the commit, leave it as the pre-commit note rather than editing it into a post-commit changelog. Maintained architecture, design references, and coding standards belong in `docs/`.
