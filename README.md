# Whip Docs

See what a codebase is made of, watch it change, and follow a value through it.

Whip Docs draws a project as an architect's model. Folders are terraces, files are slabs, and the types and functions on them have their own shapes. Come closer and things open: a file shows its functions, a function shows its arguments, what it does with them and what it returns. Threads show what relies on what.

It reads Rust, TypeScript, JavaScript, JSX/TSX, Svelte 5, Python, Lua, Kotlin, Zig, C#, C, C++ and Odin. Everything happens on your computer. There is no account and no server.

## Run it

You need Node.js 22 or later, a Rust toolchain, and the [system packages Tauri needs](https://tauri.app/start/prerequisites/).

```bash
git clone https://github.com/MrScripty/whip-docs.git
cd whip-docs
npm run setup
npm run dev:desktop
```

Then choose **Open a folder**.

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

**Key**, at the bottom left, explains the shapes and lines. **Outline** lists the same parts as text, for keyboards and screen readers, and still works on computers that cannot draw the model.

What you select stands out and the rest steps back. Edits show up as they are saved: a changed part warms up and cools down again, and work outside the view warms the edge of the window it lies behind.

## What it can and cannot know

The model comes from reading source code, without compiling or running it. Where the code itself does not settle what a call refers to, the connection is drawn fainter and described as probable, or left out. [Language coverage](docs/design/grammar-qualification.md) lists the known gaps.

## Work on it

```bash
npm run check                                       # interface: lint, types, tests
cargo test --no-default-features --workspace        # backend
npm run test:browser                                # both together, in Chrome
```

`scripts/check` runs the same stages for hooks and hosted checks. The plan and its evidence are in [docs/plans/living-model](docs/plans/living-model/plan.md).

[MIT License](LICENSE)
