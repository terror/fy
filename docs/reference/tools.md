# Tools

## Run

`fy program.fy` runs a file. The program reads your input with `(read-line)`, so you can pipe text into it: `fy program.fy < input.txt`. `fy` starts a REPL, where definitions stay until you leave with Ctrl-D. Ctrl-C stops code that takes too long.

When a function fails in the REPL, it waits for you. Fix it and type `:retry`, or `:abort` to let the error go. `:help` lists the rest.

## Attach

`fy program.fy --live program.live` lets you in while the program runs. `fy attach program.live` opens a REPL inside it. [Live repair](../embedding/live.md) shows what you can do there, and how to add it to your own program.

Two extra functions are there for programs you run yourself, here and in the playground. A script inside your own program doesn't get them unless you add them.

| | |
| --- | --- |
| `(sleep seconds)` | waits |
| `(clear)` | clears the screen |

Together they make animations. Try `examples/game-of-life.fy`.

## Format

`fy fmt program.fy` rewrites a file in the one true style. It has no options. Add `--check` to only say whether a file needs it, which is handy in CI.

## Editor

`fy server` speaks the language server protocol over standard input and output. It gives you:

- errors as you type, with names it doesn't know shown as warnings, since your program may add them
- completion, for your names, exported names after `module.`, and everything built in
- the parameters of a function as you call it, and its comment when you hover
- go to definition, and every use of a name, across files
- renaming inside a file, which refuses when the new name would clash
- formatting
- colors that know a function from a variable
- an outline of the file
- folding, and growing the selection bracket by bracket

Point your editor at `fy server` for files that end in `.fy`. In Neovim:

```lua
vim.filetype.add({ extension = { fy = 'fy' } })

vim.lsp.config('fy', { cmd = { 'fy', 'server' }, filetypes = { 'fy' } })
vim.lsp.enable('fy')
```
