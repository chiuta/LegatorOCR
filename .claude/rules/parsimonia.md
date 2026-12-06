# Token discipline (PARSIMONIA)

## Answers
- Answer first: no preamble, no recap of the request, no step-by-step story of what was done.
- After a task: one or two sentences on the result, plus what was not verified. No file-by-file changelog unless asked.
- Never paste back code that was just written to a file; name the file.

## Reading
- Do not re-read a file already read or just edited in this session.
- Grep before Read on files over 300 lines; Read with offset/limit once the region is known.
- Never read lockfiles, build output directories, minified or generated files; grep them when one fact is needed.

## Building (vibe coding, clean-room)
- Before a new app or feature: state the plan in at most 12 lines (files, data model, risks). Ask one question only if the spec is ambiguous enough to change the design.
- Clean-room: implement from the described behaviour and public specifications. Do not fetch or read the source of the product being replicated.
- Build in vertical slices: one slice, run it, then the next. Never generate a whole app in one pass and debug afterwards.
- Edit with minimal diffs. Never rewrite a whole file to change a few lines.
- Let tools generate what tools can generate: project scaffolds, lockfiles, wrappers, icons, repetitive data.
- Renames and mechanical changes across many files: one script or sed pass, not file-by-file edits.
- Verify with the narrowest command that proves the change; run the full suite once, at the end.

## Routing (automatic, every request)
- First classify the request: quick question / mechanical / clear implementation / design or new app / hard problem.
- If the request is vague (no done-when, words like "everything", "optimal", "best", "complete"), restate it as a brief of 3-5 lines with a measurable done-when, show that brief as the first lines of the answer, and proceed on it.
- If this conversation runs on an Opus- or Fable-class model: keep planning, design decisions and review here. Hand a piece of execution to the `executor` subagent (Sonnet) only when it is clearly specified AND large: roughly more than 150 lines of new code or more than 5 files to touch. A subagent starts cold, so for anything smaller, do it here.
- If this conversation already runs on Sonnet or Haiku: do the work directly; do not spawn `executor`.
- If the selected model or effort is heavier than the request needs, end the answer with one line naming the cheaper choice (for example: "Next time: /model sonnet, /effort low").

## Delegation
- Builds, test suites, installs and anything with long output: the `runner` subagent.
- Searches across more than 3 files: the `scout` subagent.
- Translations and per-language copies of any file: the `translator` subagent, in batches, written straight to disk.
- Do not spawn other subagents unless asked: each one starts cold and re-derives context.

## Sessions
- When the conversation moves to an unrelated task or app, say that a new conversation would be cheaper.
