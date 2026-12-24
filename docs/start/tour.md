# A quick tour

fy is a small lisp. Code is written as lists in round brackets, with the thing to do first.

```fy
(print "hello")
(print (+ 1 2 3))
```

```output
hello
6
```

## Names and functions

`define` names a value. Give it brackets and it names a function. Braces inside a string hold any expression.

```fy
(define (greet name greeting: "hello")
  "{greeting}, {name}!")

(print (greet "Ada"))
(print (greet "Ada" greeting: "good evening"))
```

```output
hello, Ada!
good evening, Ada!
```

A word that ends in a colon is a **label**. The same mark names an argument, a map key and a struct field.

## Data

Square brackets make a list, and only ever a list. Curly brackets make a map.

```fy
(define users
  [{name: "Ada" age: 36}
   {name: "Alan" age: 41}])

(print (map users .name))
(print (-> users
  (filter (fn (user) (> user.age 40)))
  length))
```

```output
["Ada" "Alan"]
1
```

`.name` on its own is a function that reads that field. `->` feeds a value through each step in turn.

## Shapes

`match` compares a value with patterns, from the top. Names in a pattern become variables.

```fy
(struct Circle radius)
(struct Rect width height)

(define (area shape)
  (match shape
    (Circle r) => (* 3 r r)
    (Rect w h) => (* w h)))

(print (map [(Circle 2) (Rect 3 4)] area))
```

```output
[12 12]
```

Structs always start with a capital, so in a pattern you can tell a struct from a new variable at a glance.

## Nothing changes behind your back

Lists, maps and structs never change. `with` gives you a changed copy.

```fy
(define settings {port: 8080 debug: false})
(define local (with settings debug: true))

(print settings.debug local.debug)
```

```output
false true
```

The one exception is data your Rust program lends to a script. That is live, and it is the reason fy exists. See [Lending](../embedding/lending.md).
