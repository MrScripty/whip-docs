# Issues

| Id | Severity | Finding | Disposition |
| --- | --- | --- | --- |
| 1 | important | Linking looked up types before any were settled and stopped on real projects (`class User(db.Model)`) | fixed with a test; the service now also answers when reading fails |
| 2 | important | Regrouping every relation on every frame cost 30 to 120 ms on projects above 1,500 files | fixed: numeric index, regrouped at most every 90 ms; 60 frames a second at the largest project tried |
| 3 | important | Parts vanished when the thing around them was mostly out of view | fixed: view test measures distance to the sides of the view |
| 4 | important | An agent went on working when the program that started it was told to quit | fixed: quit signals and closing the window both end it, with a test. A program that is killed outright cannot end its agent |
| 5 | important | The Debian package failed because Cargo also found the test bridge as a second program | fixed: the bridge lives outside `src/bin` |
| 6 | minor | Zooming could end at bare floor with nothing in view | fixed: the nearest view depends on the parts around the pointer |
| 7 | minor | WebKitGTK drew the model over the fades behind the header and footer | fixed |
| 8 | important | Reading and changing memory looked the same, and without a selection every connection looked like a call | fixed: each kind has its own line, also without a selection when seen from near by |
| 9 | important | Files beyond the first 12,000 were left out of the picture, and files above 1 MB silently in every project | fixed: every file is drawn; what is not read yet is paler and opens on approach |
| 10 | important | Walking the model with the arrow keys was silent in a screen reader, and choosing something lost the keyboard focus. The automated checker had found nothing wrong | fixed: the model is a tree that names the part reached; heard with Orca in the desktop program |
| 11 | minor | The view slid away from the selection when neighbouring parts grew | fixed: the view stays with what is looked at |
| 12 | minor | Trouble an agent had recovered from stayed on the screen | fixed |
| 13 | minor | The desktop test had broken unseen, because hosted checks never ran it | fixed: it runs whenever packages are built |
| 14 | important | On Linux a screen reader was not told when an agent started, finished or failed | fixed: the program announces it; heard with Orca |
| 15 | minor | The desktop test once got no answer from the Windows driver within 30 s. It passed in thirteen other runs, the last in 9 s after a full build | open: cause unknown; it now waits longer and fails clearly |
| 16 | important | Turning off following of a terminal right after turning it on could show it as on again for a moment | fixed: the last wish is what is shown, and wishes are carried out in order |
| 17 | important | Rust files were not connected to each other when no `Cargo.toml` was in the opened folder | fixed: such a crate begins where its `lib.rs` or `main.rs` is |
| 18 | important | A followed value was told wrongly: `const item = kind` as "kept as kind", and a call without the name of what was called | fixed: "kept as item = kind", "made by totalOf(...)" |
| 19 | important | In crowded folders, parts could stand on top of each other: thousands in a project of 8,897 files | fixed: arranging ends when nothing overlaps, not after a fixed number of rounds |
| 20 | important | In a large project an edit appeared after two seconds, because Git was asked about every file | fixed: only edited paths are asked about while the last commit stays the same |
| 21 | important | The history of a part said "Merge pull request #20 from…" instead of what changed | fixed: merges are told by their title |
| 22 | minor | Names too faint to read stood all over the background of a selection | fixed: only places and the selection's neighbours keep their names there, and those can be read |
| 23 | minor | Following a value told the same step up to five times | fixed: once in each place |
| 24 | important | A followed value formed in several places read as one chain in the panel (found by a reader who saw only pictures) | fixed: the string breaks where a branch ends, and says where it goes |
| 25 | important | Kinds of connection between the same two parts were drawn over each other and could not be told apart | fixed: side by side for functions and types; one line for whole files and folders |
| 26 | minor | What a selection relies on had no line when it was out of view | fixed: a line to the edge, with its name |
| 27 | minor | File symbols looked like boxes to tick; the key left out the shapes inside functions and the timeline | fixed |
| 28 | minor | With nothing selected, crossing lines show that areas are connected but not which file uses which | fixed: pointing at a part brings out its own lines and names, and quiets the others |
| 29 | minor | A followed value listed every small step inside each function | fixed: only how it arrives and leaves; the steps in between open on request |
