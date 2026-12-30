---
name: fy
description: Write, run, test and debug fy, the embeddable lisp for Rust, and embed it in Rust programs. Use when a task touches `.fy` files, the `fy` command, the `fy` crate (`fy::Vm`, `HostType`, `Package`), or adding a scripting language to a Rust program with fy.
---

# fy

fy is a small lisp that lives inside Rust programs. It looks like Scheme or
Clojure and isn't either one, so don't write it from memory of those. Read
[Write this](#write-this) before your first line.

It is pre-alpha and changes often. This skill describes 0.5.0. If
`fy --version` says something newer, believe `fy check` and the
[documentation](https://terror.github.io/fy/docs/) over this page.

## Set up

```sh
fy --version || cargo install fy-cli   # or: brew install terror/tap/fy
echo '(print "hello")' > hello.fy
fy hello.fy
```

For a Rust program, run `cargo add fy` and read
[references/embedding.md](references/embedding.md).

To keep this skill, copy the whole `skills/fy` folder of
https://github.com/terror/fy to where your agent looks for skills, such as
`.claude/skills/fy` in a project or `~/.claude/skills/fy` for all of them.

## Work like this

1. Write the code, with tests that use `fy/test`.
2. `fy fmt foo.fy` formats it. There is one style and no options, so don't line
   things up by hand.
3. `fy check foo.fy` finds names that aren't defined, unused variables and more,
   without running anything.
4. `fy test` runs the tests in every file under the current folder.

Errors point at the line and say what was expected. Read the whole message: it
often names the fix. All four commands fail with a non-zero exit code.

| | |
| --- | --- |
| `fy foo.fy a b` | runs a file, with `["a" "b"]` in `process.arguments` |
| `fy fmt --check foo.fy` | only says whether it is formatted |
| `fy check --deny all foo.fy` | makes warnings fail too, for CI |
| `fy test foo.fy` | runs the tests of one file |
| `fy foo.fy --record foo.run` | records a run, for `fy replay foo.run` |

Plain `fy`, `fy attach` and `fy replay` wait for someone to type. To try
something, write a file and run it.

## Write this

| Write | Not |
| --- | --- |
| `(define x 1)`, `(define (f a) ...)` | `def`, `defn`, `defun` |
| `(fn (x) (* x 2))` | `lambda`, `#(...)` |
| `(let (x 1 y 2) ...)` | `(let ((x 1) (y 2)) ...)`, `(let [x 1] ...)`, `let*` |
| `[1 2 3]`, only ever a list | `(list 1 2 3)` |
| `{name: "Ada" "home town": "London"}` | `{:name "Ada"}`, `{"name" "Ada"}` |
| `(put map key value)` for a key you worked out | `{(key): value}` |
| `true`, `false`, `nil` | `#t`, `#f`, `null` |
| `(= a b)`, `(not (= a b))` | `==`, `equal?`, `!=` |
| `(if test then else)`, always with both | `(if test then)`, which is `(when test ...)` |
| `(cond test => value else => value)`, always with `else` | `(cond (test value) ...)` |
| `(begin ...)` for several steps in one arm | `do`, `progn` |
| `"hi {name}"`, `"{(+ 1 2)}"`, `"\{plain}"` | `format`, `str`, `+` on strings |
| `(string a b)`, `(append xs ys)`, `[& xs y]` | `concat`, `+` on lists |
| `(length x)`, `(get xs 0)` | `count`, `len`, `nth` |
| `(map xs f)`, `(filter xs f)`, `(join xs ", ")` | `(map f xs)`: the collection comes first |
| `(fold xs 0 +)` | `reduce` |
| `(f & arguments)`, `(max & numbers)` | `(apply f arguments)`, `(max numbers)` |
| `(for (i (range 0 3)) ...)` | `(range 3)`, `dotimes`, `doseq` |
| `(for ([key value] (entries map)) ...)` | `(for ([key value] map) ...)` |
| `(for (c (characters text)) ...)`, `(slice text 0 1)` | `(for (c text) ...)`, `(get text 0)` |
| `(with user age: 37)` | `(set! user.age 37)` |
| `; a comment`, `#;(skipped form)` | `//`, `#\| \|#` |

There is no `return` and no `break`. The last expression is the result, and a
named `let` stops when it doesn't call itself.

## The language in one file

Brackets have one meaning each: `( )` is code, `[ ]` is a list and `{ }` is a
map. A word that ends in a colon is a label. The same mark names an argument, a
map key and a struct field, and `name:` alone is short for `name: name`.

```fy
(struct Item name price count: 1)

; labels come after the other parameters, and may have a default
(define (receipt items tax: 0.2)
  (define net
    (fold items 0
      (fn (sum item) (+ sum (* item.price item.count)))))
  {net: total: (* net (+ 1 tax))})

(define items [(Item "tea" 4) (Item "cake" 3 count: 2)])

(define {net: total:} (receipt items tax: 0.5))

(print "net {net}, total {total}")
(print (map items .name))
(print (-> items
         (filter (fn (item) (> item.count 1)))
         (map .name)
         (join ", ")))
```

```output
net 10, total 15.0
["tea" "cake"]
cake
```

`match` takes data apart. The same patterns work in `define`, `let`, `for` and
parameters.

```fy
(struct Circle radius)

(define (describe value)
  (match value
    (or nil false) => "nothing"
    (when n (and (number? n) (< n 0))) => "negative"
    [] => "an empty list"
    [first & rest] => "{first} and {(length rest)} more"
    {name: age: a} => "{name} is {a}"
    (Circle r) => "a circle of {r}"
    _ => "something else"))

(for (value [nil -5 [1 2 3] {name: "Ada" age: 36} (Circle 2) "x"])
  (print (describe value)))
```

```output
nothing
negative
1 and 2 more
Ada is 36
a circle of 2
something else
```

Loops, state and errors:

```fy
(struct NotFound name)

(define ages {ada: 36})

(define (age-of name)
  (or (get ages name nil) (raise (NotFound name))))

(define (try-age name)
  (try (age-of name)
    (catch
      (NotFound name) => "no {name}"
      (Error message) => "broken: {message}")))

(print (try-age "ada") (try-age "bob"))

(define count 0)
(while (< count 3)
  (set! count (+ count 1)))

(define (digits n)
  (let loop (n n found [])
    (if (< n 10) [n & found] (loop (div n 10) [(mod n 10) & found]))))

(print count (digits 2026))
```

```output
36 no bob
3 [2 0 2 6]
```

## Easy to get wrong

- **Lists, maps and structs never change.** `put`, `remove` and `with` give you a
  changed copy. Only variables change, with `set!`.
- **Missing keys are errors**, with both `map.key` and `(get map "key")`. Write
  `(get map "key" nil)` if the key may not be there. Label keys are strings.
- **`put` is for maps.** To replace an item of a list by position, use
  `fy/array`. It is also the one to use when you look up many positions.
- **`first` and `rest` fail on an empty list.** Match on `[]` instead.
- **Only `false` and `nil` count as false.** `0`, `""` and `[]` are true.
- **`/` gives a float**, so `(/ 6 2)` is `3.0`. Use `div` and `mod` to stay whole.
- **Structs start with a capital** and match with `(Point x y)` or `(Point x: a)`.
  A map pattern such as `{x: y:}` fits any struct with those fields, too.
- **An arm holds one expression.** Wrap several in `(begin ...)`.
- **Top-level code runs from top to bottom.** Functions may call ones defined
  further down, but a value must be defined before the line that uses it runs.
- **A name can be defined once** in a file. Use `set!` to change it.
- **A variable hides a module with the same name.** With `(import fy/path)`, call
  the parameter `file`, not `path`.
- **Braces in strings start a hole.** For JSON or regular expressions, use a raw
  string: `r"\d+"`, or `r#"{"a": 1}"#` when it holds quotes.

## Built in

The collection or text comes first, so everything fits in a `->` pipeline. The
exception is `cons`.

| | |
| --- | --- |
| Lists | `append` `any?` `all?` `cons` `drop` `take` `filter` `find` `first` `rest` `fold` `map` `range` `reverse` `sort` `sort-by` `zip` |
| Maps | `get` `put` `remove` `keys` `values` `entries` |
| Any of them | `contains?` `empty?` `length` |
| Text | `characters` `words` `join` `split` `lowercase` `uppercase` `parse-number` `replace` `slice` `starts-with?` `ends-with?` `string` `trim` |
| Numbers | `+` `-` `*` `/` `div` `mod` `<` `>` `<=` `>=` `=` `abs` `sqrt` `floor` `ceiling` `round` `max` `min` |
| Other | `print` `read-line` `error` `raise` `not` `symbol` |
| Questions | `number?` `integer?` `float?` `string?` `symbol?` `boolean?` `nil?` `list?` `map?` `function?` |

The parameters of each are in
[Built-in functions](https://raw.githubusercontent.com/terror/fy/master/docs/reference/builtins.md).

## Modules, library and tests

Each file is a module. `(export area)` in `shapes.fy` makes `area` available, and
`(import shapes)` in another file reaches it as `shapes.area`. Folders use a
slash, `as:` picks another name, and `only: [area]` brings in the name itself.

The library is imported the same way: `fy/array`, `fy/files`, `fy/json`,
`fy/math`, `fy/path`, `fy/process`, `fy/random`, `fy/regex`, `fy/set`, `fy/test`,
`fy/text` and `fy/time`. Read the
[Library](https://raw.githubusercontent.com/terror/fy/master/docs/reference/library.md)
page before you write a helper, since it may be there already.

Versions after 0.5.0 also have packages. `fy add <git address>` puts one in
`packages.fy`, and `fy install` fetches those listed there. Ask before you add
one, since its code can do whatever the program can. See
[Packages](https://raw.githubusercontent.com/terror/fy/master/docs/language/packages.md).

```fy
(import fy/json)
(import fy/test only: [check check-error test])

(define (names text)
  (map (json.parse text) .name))

(test "reads names"
  (check (names r#"[{"name": "Ada"}]"#) ["Ada"]))

(test "needs a list"
  (check-error (first []) "list is empty"))
```

`fy test` runs those. Running the file itself skips them.

## Macros

Use a function unless an argument must run more than once, or not at all.

```fy
(macro (repeat count body ...)
  (for (_ (range 0 count))
    body ...))

(repeat 2
  (print "hello"))
```

```output
hello
hello
```

Names inside a macro never clash with those of the caller. Several shapes and the
rest are in
[Macros](https://raw.githubusercontent.com/terror/fy/master/docs/language/macros.md).

## Read more

- [references/embedding.md](references/embedding.md): run scripts from Rust, lend
  them your structs, set limits
- [Library](https://raw.githubusercontent.com/terror/fy/master/docs/reference/library.md):
  every function of the library
- [The documentation](https://github.com/terror/fy/tree/master/docs): a page for
  each part of the language, where every example is tested
- [Example programs](https://github.com/terror/fy/tree/master/examples)
- [fumi](https://github.com/terror/fumi): a text editor written in fy, for how a
  larger program is put together
