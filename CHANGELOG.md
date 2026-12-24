# Changelog

## Unreleased

### Added

- Functions, patterns, structs, errors, modules and tail calls, compiled to
  bytecode
- Macros written as patterns and templates, which never confuse their names with
  yours
- A runtime you can put in a Rust program, with a moving garbage collector
- Lending: give a script a mutable borrow of your struct for the length of one
  scope
- Errors that point at the code, suggest the name you meant and show the calls
  that led there
- Limits on how long a script may run and how much memory it may use
- `(read-line)`, to read input
- `(sleep seconds)` and `(clear)`, for programs you run yourself
- `fy <file>` to run a program, and `fy` on its own for a REPL
- `fy fmt`, a formatter with no options
- `fy server`, a language server with errors, completion, hover, go to
  definition, references, rename, formatting, an outline and folding
- A website with documentation and a playground that runs in your browser
