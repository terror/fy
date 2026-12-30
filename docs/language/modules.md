# Modules

Each file is a module. `export` lists the names other files may use.

```text
; shapes.fy
(export area)

(define (area width height)
  (* width height))
```

`import` loads it once and gives you a name to reach through.

```text
; main.fy
(import shapes)

(print (shapes.area 3 4))
```

- **Structs** bring their test along: `(export Point)` lets other files use `Point?` too.
- **Folders** use a slash. `(import lib/shapes)` loads `lib/shapes.fy` and calls it `shapes`.
- **`as:`** picks another name: `(import lib/shapes as: s)`.
- **`only:`** brings in the names themselves: `(import lib/shapes only: [area])`.

Paths start from the folder of the file you ran. Two files can't import each other in a circle.

`(import fy/json)` loads a module from the [library](../reference/library.md), which has JSON, text, files, tests and more.

Code from other people comes in [packages](packages.md).

`(import host/app)` is special. It names something your Rust program [lends](../embedding/lending.md).
