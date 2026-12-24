# Living model

- Status: `Complete`
- Composed-design review: `applicable` (below)
- Issues: [issues.md](issues.md)

## Objective

Whip Docs shows how a codebase is built and why, as one place you can look at
instead of reading it line by line. A person opens a project, sees all of it,
zooms from folders to files to classes to the inside of a function, follows a
value back to where it was formed, selects a part and says what should change,
watches an agent change it, and later finds their own words attached to it.

## Design

**The site model.** The project is drawn like an architect's site model.

- *The ground is what the code is.* Folders are terraces; files, types and
  functions sit inside the thing that contains them, so containment needs no
  lines. Position never depends on zoom, which lets people remember places.
  Within every container, what starts work sits left and what it relies on sits
  right.
- *The air is how it connects.* Relations are threads above the ground. Shape of
  the thread is the kind of relation; a thread tapers from user to used.
- *Shape is kind, colour is meaning.* Shapes say folder, file, type, contract,
  function, data. Colour is reserved for what is changing, your words, and the
  direction of a connection.
- *Attention is depth.* Selecting something leaves its branch and its
  connections at full strength; everything else recedes into the background
  colour. It stays visible, so the whole is never lost.
- *Zoom is detail.* A container opens when it is large enough on screen to read,
  or when it is entered.

**Calm Technology.** Each principle decides something concrete:

| Principle | Decision | Shown by |
| --- | --- | --- |
| Smallest possible attention | No dialogs, toasts or badges. One quiet status line. Panels exist only while something is selected. | a change elsewhere is shown, and takes no attention; a panel is there only while something is selected |
| Inform and create calm | Nothing moves unless the code, the agent or you moved it. Rendering stops when nothing changes. | it is still while nothing happens |
| Use the periphery | Agent work warms the place it touches and cools over time; work outside the view warms the nearest screen edge. | a change elsewhere is shown, and takes no attention; what was noticed fades by itself |
| Best of technology and humanity | People say why, in their words. The machine records what happened, and never writes the why. | the reasons are in the words of a person, to the letter |
| Communicate without speaking | State is shown on the model itself before it is written anywhere. | a change elsewhere is shown, and takes no attention; every kind of connection is told apart, in the model and in words |
| Work even when it fails | No 3D: the outline still works. No agent or Pumas: the model, words and timeline still work. Broken syntax: the file stays, marked as partly read. | it still works when the model cannot be drawn; it still works without any agent; a file that is broken for a while stays, and says so |
| Minimum technology | No account, server or telemetry. History comes from Git. Words are plain files in the project. | nothing leaves this computer; looking leaves nothing behind |
| Respect social norms | Nothing leaves the machine unless you start an agent. Hooks are installed only when asked. | nothing leaves this computer; a terminal is followed only while that is wanted |

The last column names tests that drive the running program in a browser: the last one in
`tests/browser/agents.test.ts`, the others in `tests/browser/calm.test.ts`. They show that
the decisions hold, not that a person finds the result calm; only use can tell that.

## Binding decisions

1. **Identity is a readable path**, `src/a.ts#Class.method`, with an ordinal for
   duplicates. It survives edits elsewhere in the file. File renames recorded by
   Git carry it forward. The byte-offset identities are removed.
2. **Written facts, honest resolution.** Tree-sitter reads what is written in all
   14 dialects. A linker resolves names through scope, imports and declared
   types (`exact`), or through a unique name in the project (`inferred`, drawn
   dashed). Anything else is counted as unresolved, never guessed.
3. **Value flow** is recorded per function: arguments, bindings, results,
   returns, reads and writes. A trace walks it across files on request.
4. **The workspace is live.** One Rust owner watches the project, re-reads only
   changed files and publishes ordered patches.
5. **Intent is a project artefact.** Each quote is one immutable, content-named
   file in `.whip/intent/`, so it travels and merges with the project. Records
   hold the exact words, the time, the targets and nothing written by a model.
   What an agent run changed is a separate, factual record that cites the quote.
6. **History is Git plus the present.** The timeline reads commits, builds the
   structure at each, and places quotes at their dates. Nothing is duplicated.
7. **Agents are the user's own.** Claude Code and Codex run as child processes in
   the project. Local models are reached through Pumas (contract 1, 0.9.0+).
   Activity from agents started elsewhere arrives through optional hooks.
8. **One request type, two transports.** Tauri carries it in the product. A
   token-guarded loopback bridge, built only with a feature, carries it in tests
   so a real browser exercises the real backend.
9. The rust-analyzer service, the Cargo extractor, the app-data intent journal
   and the first scene are superseded and removed when their replacement lands.
   The journal was never released and no journal exists to migrate.

## Composed-design review

- *Independent concerns:* reading syntax (`syntax`, `flow`), linking and tracing
  (`model`), liveness (`project`), history (`history`), words (`words`),
  agents (`agent`), transport (`service`, `wire`), drawing (`src/scene`), interface (`src/ui`).
- *What callers know:* only durable keys and the generated contract types. The
  scene knows nodes, edges and emphasis; it knows nothing of agents or Git.
- *Representative changes:* a new language touches `syntax` and one flow table; a
  new agent touches one file in `agent`; a new visual state touches the palette.
- *Deletion test:* removing `workspace` spreads diffing over every consumer;
  removing the bridge leaves only simulated evidence for the interface; removing
  `flow` removes traces, which are an objective.
- *Contained complexity:* linking and layout. Both are pure and tested alone.

## Milestones

| | Goal | State |
| --- | --- | --- |
| 1 | Code model: durable identity, value flow, linking, trace, live workspace | `Complete` |
| 2 | Site model: new scene and interface on the live model | `Complete` |
| 3 | Words and time: intent in the project, history, timeline | `Complete` |
| 4 | Agents: scoped prompts, live work, hooks, Pumas | `Complete` |
| 5 | Finish: accessibility, scale, packaging, documentation | `Complete` |

Measured on this machine, which was busy with other work: moving along the
timeline takes 9 to 320 ms per step in this repository (133 commits) and 220 to
840 ms in a project of 1,500 files and 3,000 commits. Frames keep coming at
17 ms (median) while it is dragged.

With 3,621 files and 104,000 parts, frames come every 17 ms (median and 95th
percentile) while zooming in and out, in Chrome on an RTX 5090 laptop. Opening it took
10 s. With the 12,000 files that are read at once (312,000 parts) the median stays at 17 ms, one
pass had a 95th percentile of 83 ms, and opening took 38 s. A folder with 24,154
source files is shown whole, half of them unread: it opened in 13 s and stayed at 17 ms
per frame, and a file in it was read 2 s after it was chosen. The WebKitGTK window ran
at 32 ms per frame on the virtual test screen, where an empty page is no faster.

Later work made opening and following faster. The machine was busy, so the version
before and the one after took turns under the same load, two or three times each. The
answers of the backend were the same to the byte.

| What | Before | After |
| --- | --- | --- |
| Open 2,160 files, until the model is on screen | 5.8 to 8.6 s | 2.3 to 3.6 s |
| Open 8,897 files | 27 to 32 s | 12 to 16 s |
| Open 24,154 files, 12,000 of them read | 36 to 43 s | 16 to 20 s |
| The backend's part of 8,897 files, on a quieter machine | 9.1 to 9.8 s | 2.6 to 3.4 s |
| An edit in 8,897 files, until the interface hears of it (median) | 3.6 to 4.4 s | 0.8 to 0.9 s |
| The same on a quieter machine | 1.8 to 2.1 s | 0.5 to 0.7 s |
| One step along the timeline there (median) | 1.5 to 3.9 s | 0.9 to 1.1 s |
| Looking inside a function there (median) | 174 to 379 ms | 124 to 148 ms |
| Most memory the backend used for 8,897 files | 716 to 722 MB | 533 to 539 MB |

After an edit in that project the window stood still twice, for 260 to 610 ms each. It
now does so for 80 to 260 ms each, measured in turns on the same busy machine.

## Acceptance

| Id | Claim | Evidence | Status |
| --- | --- | --- | --- |
| A1 | Every dialect yields structure, calls and argument flow from real syntax | focused, automated | `satisfied` (`src-tauri/tests/flow`, `model::tests`; `tests/browser/languages.test.ts` has each of the 14 dialects find a call in another file and follow its argument back, in the running program) |
| A2 | An argument is followed across files to where it was formed | integration + user-workflow | `satisfied` (`tests/browser/explore.test.ts`) |
| A3 | A file edit reaches the screen without reloading or moving the view | system, automated | `satisfied` (`tests/browser/explore.test.ts`, `project::tests`) |
| A4 | The whole graph of a 4,000-file project stays interactive on this machine | measurement | `satisfied` (3,621, 12,000 and 24,154 files, measured above) |
| A5 | A selected branch reads apart from everything around it | user-workflow, screenshots | `satisfied` (reviewed screenshots of three projects, light and dark) |
| A6 | A prompt on a branch records the exact quote, runs an agent, and shows its work live | system, real agent | `satisfied` (`tests/browser/agents.test.ts`, `project::tests::agents`; real runs of Claude Code 2.1.357 from the panel and from a terminal, and of OpenCode 2.4.4 with a 4B model served by Pumas 0.9.0) |
| A7 | Quotes persist, stay attached through edits and renames, and read as a dated history | contract + user-workflow | `satisfied` (`words::tests`, `project::tests`, `tests/browser/words.test.ts`) |
| A8 | Scrubbing the timeline shows the structure and words at that time | system | `satisfied` (`project::tests`, `tests/browser/words.test.ts`) |
| A9 | The packaged desktop app does the above through real Tauri IPC | release-artifact, required-real | `satisfied` on Linux and Windows (`tests/desktop/program.test.ts`, with a stand-in for the agent). On macOS, which has no driver for web views, the backend tests pass on Intel and the packaged program starts on Intel and on Apple Silicon. Nobody has used it by hand on macOS or Windows |
| A11 | Kinds of connection are told apart by shape, in the model and in words | user-workflow, screenshots | `satisfied` (`tests/browser/calm.test.ts`, `src/scene/web.test.ts`, [picture](../../images/kinds-of-connection.png)) |
| A10 | Everything is reachable by keyboard and named for assistive technology | user-workflow | `satisfied` by automated checks (`tests/browser/access.test.ts`, axe in light and dark, and the keyboard paths in `explore.test.ts`), and heard with Orca 46.1 in the desktop program: the controls, search, outline, timeline, prompt box, notes, history and every part the arrow keys reach |

Codex was at its usage limit, so the real program (0.179.0) was run with a model on this
computer instead. It worked from the panel, and its events are the ones in the tests.

WebKitGTK does not pass live messages on to screen readers, so on Linux the program
announces them itself. Orca was heard to say when an agent started and when it finished.

Pumas 0.9.0 was published on 24 December 2026. The program from its Debian package
(build `ci-51505452969-1`) was run with a library of its own, beside Whip Docs from its
own Debian package in a real window. The agent found the model, a 4B one, made the change
it was asked for, and the outcome was kept beside the quote. That took 44 s. Whip Docs
also said the right thing with no model served, with Pumas stopped, and with Pumas 0.8.2.
Pumas itself was not installed for this: its own window was not part of the test.

Two readers who had seen nothing of the program (AI agents, not people) were shown only
pictures of it. Both could say what was selected, what used it and what it relied on, and
the first could say what had been asked and changed. What misled or slowed them became
issues 24 to 28. After the first fixes the second one named every origin of a followed
value and the way from each. Neither replaces the verdict of the user.

## Re-plan triggers

WebKitGTK cannot draw the scene interactively; an agent's stream format cannot be
followed; committing words to the project proves unacceptable to the user.
