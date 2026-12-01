# Performance work

Each file here covers one area of Bientôt: how it was measured, the numbers before and after a
change, what limits it, and what was tried and dropped. Every measurement can be run again with
the command its file gives.

The rules for this work:

- One area at a time, measured before any code changes.
- Measure with a bench that is kept in the repository, run several times, on the same data.
- Change code only for a clear gain. A gain in the noise, or under 20 %, is written down here
  and the code stays as it is.
- No change in behaviour. The tests prove the same results on the same data, and a guard counts
  something stable (rows written, bytes written, queries, wake-ups) rather than timing it, so
  that CI noise cannot hide a regression or invent one.

| Area | File | Result |
| --- | --- | --- |
| Disk writes at rest (the 30-second refresh) | [writes-at-rest.md](writes-at-rest.md) | A day off with nothing to change: 37.6 KB written every 30 s → 0 |
