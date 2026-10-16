# 0004 Design codes are selectable by edition

**Context.** New editions appear every few years (ACI 318-25, AISC 360-22, second-generation Eurocodes with the first generation withdrawn on 30 March 2028; SBC 2018 → 2024). Projects stay on the edition they were permitted under, and plan reviewers' most common comment is "outdated code".

**Decision.** Each code lives in its own folder per edition behind a common interface; nationally determined parameters are versioned data per edition and country; the edition is stored in the model and stamped on every check sheet and report.

**Consequences.** Old projects keep their results; new editions are added alongside, never in place. More code to maintain; shared helpers go into `common/` or the material folder.

*2026-10-16*
