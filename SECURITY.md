# Security policy

`ttf-parser` is meant to be used with fonts from untrusted sources. These are security issues:

- a panic, an abort or a stack overflow, whatever the input data is;
- a small font that makes a single call take seconds or that hangs;
- any memory safety issue in the C API that isn't caused by violating its documented requirements.

A wrong value or outline is an ordinary bug, unless it leads to one of the above.
Please open an issue for it.

## Reporting

Please do not open a public issue. Use
[private vulnerability reporting](https://github.com/patricksmithlaravel/ttf-parser/security/advisories/new)
on GitHub instead. Include the font, or the code that generates it, the commit you have tested and
the called methods.

## Supported versions

Only the latest commit on the `main` branch of this fork. There are no backports. We cannot publish
new versions of the `ttf-parser` crate on crates.io, so 0.25.1 and older releases there will not
be fixed.
