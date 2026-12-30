# Changelog

## [0.6.0](https://github.com/terror/fy/releases/tag/0.6.0) - 2026-12-29

### Added

- `fy add`, `fy install` and `fy remove` manage packages, which are git
  repositories listed in `packages.fy`

### Fixed

- `fy check` no longer says that `add-test` isn't defined in files that use
  `test` from `fy/test`

## [0.5.0](https://github.com/terror/fy/releases/tag/0.5.0) - 2026-12-29

### Added

- `fy fmt` and `fy check` take folders
- `fy check --define foo,bar` names functions that your Rust program adds, so
  that using them isn't an error
- `process.start` in `fy/process` starts a command without waiting for it, and
  `read`, `running?`, `status` and `stop` follow it
- A skill in `skills/fy` teaches coding agents to write fy

### Changed

- A map pattern without `&`, such as `{x: y:}`, also fits a struct that has those
  fields, so a `match` may now choose an earlier arm for one

## [0.4.0](https://github.com/terror/fy/releases/tag/0.4.0) - 2026-12-29

### Added

- A library to import from: `fy/array`, `fy/files`, `fy/json`, `fy/math`,
  `fy/path`, `fy/process`, `fy/random`, `fy/regex`, `fy/set`, `fy/test`,
  `fy/text` and `fy/time`
- `fy test` runs the tests in your files
- `fy program.fy foo bar` passes arguments to the program
- The editor knows the library: completion, parameters and descriptions
- Rust programs turn the library on with the `std` feature, one module at a time
  for those that reach files, commands or the clock
- A warning, `hidden-module`, for a variable that is used as if it were the module
  with the same name
- `Package` and `Vm::package` add a module together with Rust functions that only
  it can see
- `Scope::entries`, `file`, `items` and `map` read and build collections without
  converting what is in them, and `Error::new` makes an error from any message

### Changed

- `Entry::Module` also holds the names of the module's Rust functions

## [0.3.0](https://github.com/terror/fy/releases/tag/0.3.0) - 2026-12-28

### Added

- Ctrl-C ends a program that runs with `--record` and notes where it was, so an
  endless loop can be replayed
- `Entry` has two new variants, `Interrupt` and `Start`

### Changed

- Built-in functions are faster to call, above all `get` with a default and `put`,
  which take half the time they did or less
- Adding to a map, and putting values into text, take up to a fifth less time, and
  small maps with numbers as keys up to two fifths less
- Building a very large map uses less memory
- Conditions with `and`, `or` and `not`, and `match` on a list, take fewer steps
- Programs that build many lists, structs or functions, or change a captured
  variable in a loop, run up to a third faster once compiled
- Starting another `Vm` in the same process takes about half the time
- Finding every use of a name in the editor searches the whole project, not only
  the files you have open

### Fixed

- `set!` while paused on an error changes the variable, not a copy of it, and
  `:stack` shows the new value
- A macro that repeats a misspelled name thousands of times is reported in a
  fraction of a second, instead of several seconds
- Replaying a run that was interrupted ends where the run did, instead of never
- Replaying a run that ran out of fuel ends in the same place, also when it
  used large maps
- Asking for a missing field of a struct without fields names the struct, like it
  does for every other struct
- Replaying a run that was interrupted says so when it runs out of memory first,
  instead of claiming that the program changed

## [0.2.0](https://github.com/terror/fy/releases/tag/0.2.0) - 2026-12-27

### Added

- `fy attach`, a REPL inside a program that is running, started with `--live` or
  with `fy::live` from Rust
- Errors in the REPL wait for you: fix the function and `:retry`, `:return` a
  value instead, or look at the `:stack`
- `fy program.fy --record <file>` and `fy replay <file>`, to step backwards from a
  bug
- Changing a macro in the REPL updates the functions that use it
- Ctrl-C stops code in the REPL without leaving it
- `fy::live::record`, to do the same with a script inside your own program,
  including the structs you lend it
- `Vm::attach` and `Monitor`, to build your own debugger
- `Scope::interruptible`, to stop a script from another thread
- Busy functions are compiled to machine code, in the `fy` command and with the
  new `jit` feature of the library
- A VS Code extension, in `editors/vscode`
- `fy check`, to look for mistakes without running a program, and warnings in the
  editor for unused names, unused imports, hidden built-in functions and code that
  never runs. `--allow` and `--deny`, or `fy.lints` in the editor, choose which
  ones matter, and `#;(allow unused-variable)` turns one off in a single place
- Quick fixes in the editor: remove an unused import, start an unused name with
  `_`, or allow a warning where it is

### Changed

- The garbage collector looks at new values first, so a script that holds a lot
  of data pauses far less often
- Arithmetic with three or more arguments, such as `(* 2 x y)`, is as fast as
  writing it out in pairs
- Using large maps, putting values into text, calling built-in functions and
  matching on `[]`, `nil` or a symbol take less time

### Fixed

- A macro that uses itself twice no longer takes seconds to be turned down, and
  each mistake inside a macro is reported once
- Variables shared by two functions stay shared after a full garbage collection
- A Rust function that calls back into a busy script no longer panics when the
  `jit` feature is on
- Compiling a long function no longer takes seconds and gigabytes of memory, and
  a very long one stays interpreted
- Deeply nested code no longer overflows the stack of a small thread
- A Rust function that panics leaves the `Vm` usable, if you catch the panic
- A tight limit on fuel or memory no longer stops the first script with a panic
- Your own function named like a built-in one, such as `reverse`, no longer
  breaks other built-in functions
- An error from another `Vm` can be caught, and arrives as an `Error` with its
  message, also when the other one ran out of fuel or memory
- Comparing maps that are nested inside map keys no longer overflows the stack
- Comparing, printing and sorting large values spends fuel and can be
  interrupted
- Large values are cut short in error messages
- Functions used as map keys are still found after a garbage collection
- Spreading large maps and splitting long strings stay within the memory limit
- A recording replays when a Rust function reads input or raises a value, and
  when you call a struct from Rust
- Recording data that holds the same list or map many times over is an error,
  where it could take all the memory
- Letting an error go with `:abort` never hides the next error
- `:retry` makes the call again with the arguments it had, even if the function
  changed them
- `range` refuses floats, `zip` refuses anything but lists, and `any?` and
  `all?` always return `true` or `false`
- `parse-number` refuses integers that are out of range instead of returning a
  float
- `slice` explains what is wrong with a negative position
- Renaming a name that a macro uses changes the macro too, instead of breaking
  it
- The language server ignores a broken notification instead of stopping
- The language server answers in a moment on files with thousands of lines
- The language server finds modules where `fy` finds them, and reports files
  that import each other in a circle
- The language server understands Windows paths
- The language server points at the right parameter when a call uses labels, and
  leaves the definition out of references when asked to
- The REPL reports a string without a closing quote instead of waiting for more
- Files that start with a byte order mark work, and `fy fmt` keeps Windows line
  endings
- `fy fmt` reports every file with a problem, not only the first, and never
  leaves a file half written
- `fy replay` fails when nothing ran in the recording
- `--record` and `fy::live::record` refuse to write over a file that is not a
  recording
- The REPL ends quietly when its output is closed, as in `fy | head`
- Errors show the right line, and your source as you wrote it, after unusual
  line breaks such as form feeds
- A failed `import` shows where it is, and says so when a module is there but
  can't be read
- `(error)` without a message is an error of its own instead of an empty one
- A default or a `when` pattern that uses a name before it has a value is now an
  error, where it used to crash the program
- `cond` with `else`, and `try` with `catch` or `finally`, work inside a macro
- A label a macro makes up, such as in `(fn (count: 0) ...)`, is its own and no
  longer clashes with a variable of yours
- Nested macros no longer use memory that grows with how deep they are
- A quoted map, or `with`, that gives a key twice is an error, as in any other map
- `,` works everywhere inside a `` ` `` template: in maps, labels, paths, strings and
  after `&`
- A function of your own called `begin` is called inside a body too
- `fy fmt` takes time in proportion to the size of the file
- Long functions, and files with many unknown names, compile much faster
- `...` after something in a macro that never repeats is an error where the macro
  is defined, not where it is used
- A number too large for a float, such as `1e999`, is an error, where it used to
  be read as infinity
- Errors give the right line in files whose lines end in `\r`
- An error in a path such as `a.b.c` marks the field that failed
- An exported macro can change a variable that its file keeps private
- Exporting a struct exports its test too: `(export Foo)` also gives out `Foo?`

## [0.1.0](https://github.com/terror/fy/releases/tag/0.1.0) - 2026-12-24

### Added

- Functions, patterns, structs, errors, modules and tail calls, compiled to
  bytecode
- Macros written as patterns and templates, which never confuse their names with
  yours
- A library, `fy`, to put in a Rust program, with a moving garbage collector
- Lending: give a script a mutable borrow of your struct for the length of one
  scope
- Errors that point at the code, suggest the name you meant and show the calls
  that led there
- Limits on how long a script may run and how much memory it may use
- `(read-line)`, to read input
- `(sleep seconds)` and `(clear)`, for programs you run yourself
- A command, installed from `fy-cli`: `fy <file>` to run a program, and `fy` on
  its own for a REPL
- `fy fmt`, a formatter with no options
- `fy server`, a language server with errors, completion, hover, go to
  definition, references, rename, formatting, an outline and folding
- A website with documentation and a playground that runs in your browser
