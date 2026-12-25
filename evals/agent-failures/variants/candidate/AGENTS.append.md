## Before you say it is done

- List every separate thing the request asked for, including asides in the middle of a long message. Do each one as asked. A substitute or a part left for later is a miss: do it, or say so in the first line.
- "All tests pass" means the whole suite ran, unfiltered, after your last edit. If you reran only some tests, run the suite again or say which ones you ran.
- A test must leave shared state (saved settings, files, globals) as it found it.
- Check a UI the way a person uses it: a real pointer click at the element's position, in a browser. `element.click()` in script passes even when something covers the button.
- Say where a change took effect. If a remote service, hosted database or deploy was not reached, open the reply with that, not with what the code can do.

## Shell

- `pkill -f` and `pgrep -f` match the shell that runs them and end it. Find the process by port or pid file, then `kill` that pid.
- Write files and multi-line edits with Write and Edit, not inline scripts. On Windows, Git Bash fails on commands over about 8 KB and halves backslashes.
- Do not chain a check after an edit with `;`: a failed edit then shows green on the old code. Use `&&`.
- Renaming an identifier: match the code form only. The same word is often in text people read.
