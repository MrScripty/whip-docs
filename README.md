# Whip Docs

See what a codebase is made of, watch it change, and keep the reasons for it in your own words.

Whip Docs draws a project as an architect's model. Folders are terraces, files are slabs, and the types and functions on them have their own shapes. Come closer and things open: a file shows its functions, a function shows its arguments, what it does with them and what it returns. Threads show what relies on what.

![This repository as a model, with files changed since the last commit in red](docs/images/whole-project.png)

It reads Rust, TypeScript, JavaScript, JSX/TSX, Svelte 5, Python, Lua, Kotlin, Zig, C#, C, C++ and Odin. Everything happens on your computer. There is no account and no server, and nothing leaves it unless you ask an agent that works elsewhere.

## Run it

You need Node.js 22 or later, a Rust toolchain, and the [system packages Tauri needs](https://tauri.app/start/prerequisites/).

```bash
git clone https://github.com/MrScripty/whip-docs.git
cd whip-docs
npm run setup
npm run dev:desktop
```

Then choose **Open a folder**.

To install it instead, `npm run tauri build` makes a package for your system in `target/release/bundle/`. [A workflow](.github/workflows/packages.yml) builds and starts the packages for Linux, macOS and Windows, and keeps them for two weeks. They are not signed by a known publisher, so macOS and Windows ask before they open one.

## Find your way

| To | Do |
| --- | --- |
| Move | Drag, or use the arrow keys |
| Go nearer | Scroll, or press `+` and `-` |
| Turn | Hold Shift and drag |
| Find something | Press `/` or `Ctrl K` |
| Go inside, go back out | `Enter`, `Escape` |
| See the whole project | Press `0`, or choose its name |
| Follow a value | Select a function, then one of its arguments |
| Choose several parts | Hold Ctrl (or Cmd) and choose them |
| Say what should change | Select a part and write in the yellow field |
| Go back in time | Drag along the line at the bottom, or use its arrow keys |

Close to functions and types, each kind of connection has its own line: calls, reading memory, changing memory, using a type and extending one. Around a selection the lines are told apart at any distance.

![Calls, reads, changes, type uses and inheritance around a small class, with the key open](docs/images/kinds-of-connection.png)

**Key**, at the bottom left, explains the shapes and lines. **Outline** lists the same parts as text, and still works on computers that cannot draw the model. With a screen reader both can be walked: the model says which part the arrow keys reached, what is in it and how it is connected.

Every source file is shown, up to 100,000. In projects with more than 12,000 the rest are drawn paler, and read when you come near them, select them or change them. Very large files and files that are not text stay closed.

What you select stands out and the rest steps back. Edits show up as they are saved: a changed part warms up and cools down again, and work outside the view warms the edge of the window it lies behind.

![An order followed back from totalOf to the checkout function where it was made](docs/images/following-a-value.png)

## Your words

Select anything and write what should change and why. The note stands on that part of the model from then on, and the part's panel lists everything you said about it between the commits that changed it. The words are always yours, exactly as written. Whip Docs never writes, rewords or summarises them.

Each note is a small file in `.whip/intent/` inside the project. Commit them and they travel with the code, which also means that whoever can read the repository can read them. They follow their part through edits and Git renames. When a part is gone, its notes stay with whatever contained it.

## Agents

When a coding agent is installed, the yellow field can hand your words to it. It gets the part you chose, your words exactly as written and what you said about that part before. A plumb bob hangs over the part it is working on: dark while it reads, red while it makes changes. Afterwards the note is joined to everything that changed while the agent worked.

| Agent | What is used |
| --- | --- |
| Claude Code | `claude`, with your account and settings. It may edit files; other tools need your permission in its settings. |
| Codex | `codex`, with your account, limited to the project folder |
| Models on this computer | [Pumas](https://github.com/MrScripty/Pumas-Library) 0.9.0 or later with a chat model being served, and `opencode` to edit the files |

You can also let the model show Claude Code at work in a terminal: choose the project's name, then turn that on under **Agents**. It adds hooks to `.claude/settings.local.json`, which hand events to Whip Docs through files in `.whip/live/` while the project is open. What you ask for there is kept when something came of it.

## Time

The line at the bottom is the project's Git history, up to 3,000 commits along its first parent. Move along it and the model shows the structure at that commit, with what the commit added or changed in red. Every part keeps the place it has today, so you can see what appeared where. Selecting a part darkens the commits that changed it.

## What it can and cannot know

The model comes from reading source code, without compiling or running it. Where the code itself does not settle what a call refers to, the connection is drawn fainter and described as probable, or left out. [Language coverage](docs/design/grammar-qualification.md) lists the known gaps.

## Work on it

```bash
npm run check                                       # interface: lint, types, tests
cargo test --no-default-features --workspace        # backend
npm run test:browser                                # both together, in Chrome
npm run test:desktop                                # the real program in its own window
```

The desktop test builds a release, so it runs on your computer and not in hosted checks. It needs `tauri-driver`, `WebKitWebDriver` and `Xvfb`.

`scripts/check` runs the same stages for hooks and hosted checks. The plan and its evidence are in [docs/plans/living-model](docs/plans/living-model/plan.md).

[MIT License](LICENSE)
