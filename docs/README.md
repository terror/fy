# Documentation

Learn fy, and learn to put it inside your own program. Every example here runs.

## Start

- [A quick tour](start/tour.md): The whole language in ten minutes.
- [Install](start/install.md): Get the `fy` command and run a file.
- [Work with an agent](start/agents.md): Teach your coding agent to write fy.

## Language

- [Data](language/data.md): Numbers, strings, lists, maps and structs.
- [Functions](language/functions.md): Labels, defaults, the rest of the arguments, and closures.
- [Matching](language/matching.md): Take data apart by drawing its shape.
- [Errors](language/errors.md): Raise them, catch them, clean up.
- [Macros](language/macros.md): Write code that writes code.
- [Modules](language/modules.md): Split a program into files.
- [Packages](language/packages.md): Use what others wrote, and share your own.

## Embedding

- [Your first script](embedding/first-script.md): Run fy from Rust and get a value back.
- [Lending](embedding/lending.md): Let a script work on your own structs.
- [Limits](embedding/limits.md): Decide what a script may do, and for how long.
- [Speed](embedding/speed.md): Compile busy functions to machine code.
- [Live repair](embedding/live.md): Change a program while it runs, and carry on after an error.
- [Recording](embedding/recording.md): Step backwards through a run of your own program.

## Reference

- [Benchmarks](reference/benchmarks.md): How fast it is, next to Steel, Rhai and Lua.
- [Built-in functions](reference/builtins.md): Everything that is there before you define anything.
- [Library](reference/library.md): JSON, text, files, tests and more, ready to import.
- [Tools](reference/tools.md): The REPL, recordings, the formatter, tests, `fy check` and the language server.
