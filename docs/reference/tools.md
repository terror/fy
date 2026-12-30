# Tools

## Run

`fy program.fy` runs a file. The program reads your input with `(read-line)`, so you can pipe text into it: `fy program.fy < input.txt`. Anything after the file name is in `process.arguments` once you `(import fy/process)`. Write `--` before arguments that start with a dash. `fy` starts a REPL, where definitions stay until you leave with Ctrl-D. Ctrl-C stops code that takes too long.

When a function fails in the REPL, it waits for you. Fix it and type `:retry`, or `:abort` to let the error go. `:help` lists the rest.

## Attach

`fy program.fy --live program.live` lets you in while the program runs. `fy attach program.live` opens a REPL inside it. [Live repair](../embedding/live.md) shows what you can do there, and how to add it to your own program.

Two extra functions are there for programs you run yourself, here and in the playground. A script inside your own program doesn't get them unless you add them.

| | |
| --- | --- |
| `(sleep seconds)` | waits |
| `(clear)` | clears the screen |

Together they make animations. Try `examples/game-of-life.fy`.

## Record and replay

Some bugs only show up once. Record the run, and you can go back through it as often as you like.

```sh
fy program.fy --record program.run
fy replay program.run
```

The replay starts where the program stopped, and `:back` goes to the line before.

```text
error: expected number, found string
step 11 of 11, `f` at program.fy:4:18
4 │   (set! total (+ total x)))
paused> x
"bar"
paused> :back 2
step 9 of 11, top level at program.fy:7:2
7 │ (f (read-line))
```

`:step` goes forward, and `:goto 1` jumps to a step. What you type sees the variables as they were at that step. If you change one, the change is gone once you move.

The file holds your program, the input it read, and what `sleep` and other functions from Rust returned. A replay reads those from the file, so it needs nothing else and doesn't wait. Don't share a recording of a program that read something secret.

If the program is stuck in a loop, press Ctrl-C. The replay then ends at the line it was on. Press it twice to stop a program that is waiting for input.

Every move runs the program again from the start, so moving through a long run takes about as long as the run did.

Your own program can record too. [Recording](../embedding/recording.md) shows how.

## Format

`fy fmt program.fy` rewrites a file in the one true style. Name a folder to format every `.fy` file in it, except those that git ignores. Add `--check` to only say whether a file needs it, which is handy in CI.

## Check

`fy check program.fy` looks for mistakes without running the program. It finds what would stop it from starting, such as a name that isn't defined, and warns about code that is probably wrong:

| | |
| --- | --- |
| `unused-variable` | a parameter or local name that nothing uses |
| `unused-import` | an import that nothing uses |
| `unreachable-code` | an arm whose cases an earlier arm already takes, or code after something that always raises |
| `hidden-builtin` | a definition at the top of a file that replaces a built-in function |
| `hidden-module` | a field read from a variable that has the name of an import, such as `path.name` in `(fn (path) path.name)` |

Start a name with `_` to say that you don't need it: `(fn (_key value) value)`. Labels and exported names are never reported, since other code may use them.

Only errors make the command fail. Warnings never stop a program, here or when you run it.

Like `fy fmt`, it takes files and folders.

`--allow` turns a warning off, and `--deny` makes it an error, which is useful in CI. `all` stands for every warning, and one you name wins over `all`:

```sh
fy check --deny all --allow unused-variable program.fy
```

Scripts for a Rust program may use functions that the program adds. `--define` names them, so that they aren't errors:

```sh
fy check --define spawn,move-to scripts
```

To turn a warning off in one place, say so in a `#;` comment before the code it is about:

```fy
#;(allow unused-variable)
(define (area width height depth)
  (* width height))
```

It covers the next expression and everything inside it, and wins over `--deny`.

## Test

`fy test` runs the tests in every file under the current folder that imports [`fy/test`](library.md#fytest), except in files that git ignores. Name files or folders to run only those.

```text
pass shapes.fy area of a square
fail shapes.fy area of a circle
1 passed, 1 failed
```

What went wrong is printed below each failure, with the line it is about. The command fails if a test does, so it works in CI. Every file starts fresh. Its imports are looked up in its own folder first, then in the folders around it, up to the one you named.

## Packages

| | |
| --- | --- |
| `fy add <address>` | adds the package in a git repository, or moves it to its newest version |
| `fy install` | fetches what `packages.fy` lists |
| `fy remove <name>` | removes a package |

`fy add` takes `--version` for a certain version, and `--name` if the package isn't named after its repository. [Packages](../language/packages.md) has the rest.

## Editor

`fy server` speaks the language server protocol over standard input and output. It gives you:

- errors as you type, with names it doesn't know shown as warnings, since your program may add them
- the warnings of `fy check`, with unused code faded
- completion, for your names, exported names after `module.`, and everything built in
- the parameters of a function as you call it, and its comment when you hover
- go to definition across files, and every use of a name in the project, except in files that git ignores
- renaming inside a file, which refuses when the new name would clash
- fixes for warnings: remove an unused import, start an unused name with `_`, or allow the warning there
- formatting
- colors that know a function from a variable
- an outline of the file
- folding, and growing the selection bracket by bracket

### VS Code

The extension is in `editors/vscode`. It isn't in the marketplace yet, so build it with [Bun](https://bun.sh) and install the file:

```sh
cd editors/vscode
bun install
bun run package
code --install-extension fy.vsix
```

It uses the `fy` command. If that isn't on your `PATH`, set `fy.path` to where it is. The play button runs the open file.

Set `fy.lints` to choose what is reported, with `off`, `warning` or `error`:

```json
"fy.lints": { "all": "error", "unused-variable": "off" }
```

### Other editors

Point your editor at `fy server` for files that end in `.fy`. In Neovim:

```lua
vim.filetype.add({ extension = { fy = 'fy' } })

vim.lsp.config('fy', { cmd = { 'fy', 'server' }, filetypes = { 'fy' } })
vim.lsp.enable('fy')
```

To choose what is reported, pass `init_options = { lints = { ['unused-variable'] = 'off' } }` in the same table.
