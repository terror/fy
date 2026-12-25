# fy

Support for [fy](https://terror.github.io/fy/), a lisp that lives inside your
Rust programs.

- Highlighting
- Errors as you type
- Completion, with the parameters of each function
- Go to definition, find every use, and rename
- Formatting
- A Run button for the open file

It uses the `fy` command, so
[install that](https://terror.github.io/fy/docs/start/install/) first. If it
isn't on your `PATH`, set `fy.path` to where it is.

To format files as you save them, add this to your settings:

```json
"[fy]": { "editor.formatOnSave": true }
```
