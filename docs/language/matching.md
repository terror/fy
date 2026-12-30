# Matching

`match` tries patterns from the top and gives the result of the first that fits. If none fits, that is an error.

```fy
(define (describe value)
  (match value
    0 => "zero"
    [] => "an empty list"
    [one] => "a list with just {one}"
    [first & rest] => "{first}, then {(length rest)} more"
    {name:} => "someone called {name}"
    _ => "something else"))

(for (value [0 [] [1] [1 2 3] {name: "Ada" age: 36} true])
  (print (describe value)))
```

```output
zero
an empty list
a list with just 1
1, then 2 more
someone called Ada
something else
```

- **Names** in small letters match anything and become variables. `_` matches anything and keeps nothing.
- **Lists** must have the same length, unless `&` takes the rest.
- **Maps** may have more keys than the pattern asks for.
- **Structs** can be matched by position or by label.

A map pattern also fits any struct that has those fields, whatever the struct is called.

```fy
(struct Circle x y radius)
(struct Label x y text)

(define (place {x: y:})
  "{x},{y}")

(print (map [(Circle 1 2 9) (Label 3 4 "hi") {x: 5 y: 6}] place))
```

```output
["1,2" "3,4" "5,6"]
```

With `&`, as in `{x: & others}`, only a map fits, because the others are given to you as a map.

## Choices and conditions

`or` accepts any of several patterns. `when` adds a test.

```fy
(define (kind n)
  (match n
    (or 0 1) => "tiny"
    (when n (< n 0)) => "negative"
    _ => "big enough"))

(print (map [0 -5 12] kind))
```

```output
["tiny" "negative" "big enough"]
```

## Everywhere else

The same patterns work in `define`, `let`, `for` and function parameters.

```fy
(define [quotient remainder] [(div 17 5) (mod 17 5)])
(define {host: port:} {host: "example.com" port: 80})

(print quotient remainder host port)

(for ([word count] [["fy" 3] ["lisp" 5]])
  (print word count))
```

```output
3 2 example.com 80
fy 3
lisp 5
```
