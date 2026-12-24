# Tools

## Run

`fy program.fy` runs a file. The program reads your input with `(read-line)`, so you can pipe text into it: `fy program.fy < input.txt`. `fy` starts a REPL, where definitions stay until you leave with Ctrl-D.

## Format

`fy fmt program.fy` rewrites a file in the one true style. It has no options. Add `--check` to only say whether a file needs it, which is handy in CI.

## Editor

`fy server` speaks the language server protocol over standard input and output. It gives you:

- errors as you type
- formatting
- an outline of the file
- folding, and growing the selection bracket by bracket

Point your editor at `fy server` for files that end in `.fy`. In Neovim:

```lua
vim.filetype.add({ extension = { fy = 'fy' } })

vim.lsp.config('fy', { cmd = { 'fy', 'server' }, filetypes = { 'fy' } })
vim.lsp.enable('fy')
```
