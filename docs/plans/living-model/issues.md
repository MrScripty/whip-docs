# Issues

| Id | Severity | Finding | Disposition |
| --- | --- | --- | --- |
| 1 | important | Linking looked up types before any were settled and stopped on real projects (`class User(db.Model)`) | fixed with a test; the service now also answers when reading fails |
| 2 | important | Regrouping every relation on every frame cost 30 to 120 ms on projects above 1,500 files | fixed: numeric index, regrouped at most every 90 ms; 60 frames a second at the largest project tried |
| 3 | important | Parts vanished when the thing around them was mostly out of view | fixed: view test measures distance to the sides of the view |
