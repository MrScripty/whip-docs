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
