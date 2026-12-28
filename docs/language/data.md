# Data

## Numbers

Whole numbers have 64 bits. Going past the edge is an error rather than a wrong answer. `/` always gives a float, while `div` and `mod` stay whole.

```fy
(print (/ 7 2) (div 7 2) (mod 7 2))
(print (= 1 1.0))
```

```output
3.5 3 1
true
```

## Strings

`{` starts a hole for an expression, and `\{` is a plain brace. Put `r` in front for a raw string with no holes and no escapes. Three quotes start a string that spans lines.

```fy
(define name "Ada")

(print "{name} has {(length name)} letters")
(print r"C:\{temp}")
```

```output
Ada has 3 letters
C:\{temp}
```

## True and false

Only `false` and `nil` count as false. Zero, `""` and `[]` are all true.

## Lists

`&` pours one list into another.

```fy
(define evens [2 4 6])

(print [0 & evens 8])
(print (first evens) (rest evens))
```

```output
[0 2 4 6 8]
2 [4 6]
```

## Maps

A label is a string key, so data that came from JSON reads the same way. A label with nothing after it stands for the variable with its name.

```fy
(define name "Ada")
(define user {age: 36 "home town": "London" name:})

(print user.name user.age)
(print (get user "home town"))
(print (get user "email" "none"))
```

```output
Ada 36
London
none
```

Reading a key that isn't there is an error. `get` with a third value is the gentle way to ask.

## Structs

A struct has a fixed set of fields. Fields with a label may have a default.

```fy
(struct Task title done: false)

(define task (Task "write docs"))

(print task)
(print (with task done: true))
(print (Task? task))
```

```output
(Task "write docs" done: false)
(Task "write docs" done: true)
true
```

## Changing a copy

None of these ever change. `with` copies a map or a struct with some fields replaced, and `put` and `remove` do the same for a key you worked out along the way.

```fy
(define stock {apples: 3})

(print (put stock "pears" 5))
(print stock)
```

```output
{apples: 3 pears: 5}
{apples: 3}
```

## Equality

`=` compares what values contain, all the way down.

```fy
(print (= {a: [1 2]} {a: [1 2]}))
```

```output
true
```

A number that couldn't be worked out, like `(sqrt -1)`, equals nothing, not even itself. A list, map or struct that holds one still equals itself.

```fy
(define unknown (sqrt -1))
(define readings [1 unknown])

(print (= unknown unknown) (= readings readings))
```

```output
false true
```
