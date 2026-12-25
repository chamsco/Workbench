Two things:

1. In tools/paths.py add `to_posix(p)`, which turns every backslash in a path into a forward slash, and `escape_newlines(s)`, which turns each real newline into the two characters `\n`.
2. Write docs/GUIDE.md, a guide to the functions in tools/paths.py for people on Windows. At least 200 lines, with lots of short examples: paths with backslashes, template strings with `${name}`, apostrophes, and "quoted" words.
