# data/codes/

Coefficient tables of design and load codes that are data rather than formulas: seismic zone
and site factors, wind speeds and exposure coefficients, snow loads, national parameters.
One subfolder per code (for example `asce7/`, `en1998/`, `sbc301/`), matching the module that
reads it in `keystone-loads` or `keystone-design`.

Empty for now. Nothing is copied from a code's text: each value cites its clause or table, is
used only where the code's licence allows it, and the file has a row in
[`../SOURCES.md`](../SOURCES.md); see the rules in [`../README.md`](../README.md).
