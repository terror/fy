# Library

These modules come with fy. Import one like a file of your own, and reach its functions through its name.

```fy
(import fy/json)

(define text (json.write {name: "Ada" age: 36}))

(print text)

(define user (json.parse text))

(print user.name)
```

```output
{"name":"Ada","age":36}
Ada
```

A name that clashes with one of yours can change: `(import fy/set as: sets)`.

## Data

### fy/array

An array finds the item at any position quickly, however long it is. Lists are better for going through items one by one.

```fy
(import fy/array)

(define names (array.from ["Ada" "Bo" "Cy"]))

(print (array.at names 1))
(print (array.to-list (array.replace names 1 "Bea")))
```

```output
Bo
["Ada" "Bea" "Cy"]
```

| | |
| --- | --- |
| `empty` | an array without items |
| `(from list)`, `(to-list array)` | from a list, and back |
| `(at array index)` | the item at a position, starting from 0 |
| `(last array)`, `(length array)` | the last item, and how many there are |
| `(push array item)`, `(pop array)` | a copy with one more at the end, or one less |
| `(replace array index item)` | a copy with another item there |
| `(update array index change)` | a copy where `change` was called on that item |
| `(slice array start end)` | the items from `start`, without `end` |

### fy/set

A set holds each item once. It is a map whose keys are the items, so `contains?`, `length` and `keys` work on it.

| | |
| --- | --- |
| `(from list)` | the items of a list |
| `(add set & items)` | a set with more items |
| `(union & sets)` | the items in any of them |
| `(intersection a b)`, `(difference a b)` | those in both, or only in `a` |
| `(subset? a b)` | whether every item of `a` is in `b` |

### fy/json

| | |
| --- | --- |
| `(parse text)` | the value that some JSON stands for |
| `(write value indent: 0)` | a value as JSON, over several lines if `indent:` is more than 0 |

## Text

### fy/text

| | |
| --- | --- |
| `(lines text)` | the lines, as a list |
| `(index text part)` | where a part starts, or `nil` |
| `(repeat text count)` | the text this many times |
| `(pad-left text width fill: " ")`, `pad-right`, `center` | fills up to a width |
| `(trim-left text)`, `(trim-right text)` | without space at one end |
| `(indent text prefix)` | puts something in front of every line |
| `(capitalize text)` | with a capital at the start |
| `(fixed number decimals)` | a number with this many decimals |

### fy/regex

```fy
(import fy/regex)

(print (regex.find-all "12 apples, 7 pears" "[0-9]+"))
(print (regex.replace "Ada Lovelace" "(\\w+) (\\w+)" "$2, $1"))
```

```output
["12" "7"]
Lovelace, Ada
```

| | |
| --- | --- |
| `(matches? text pattern)` | whether some part matches |
| `(find text pattern)`, `(find-all text pattern)` | the first match or `nil`, or all of them |
| `(groups text pattern)` | the first match and each of its groups, or `nil` |
| `(positions text pattern)` | where each match starts and ends |
| `(replace text pattern to)` | replaces every match, where `$1` is the first group |
| `(split text pattern)` | the parts between the matches |

Patterns are those of Rust's [regex](https://docs.rs/regex/latest/regex/#syntax) crate.

### fy/path

These only work on the text of a path. They don't look at your files.

| | |
| --- | --- |
| `(join first & rest)` | one path out of several parts |
| `(folder path)` | the folder around it, or `nil` |
| `(name path)`, `(stem path)` | its last part, with or without the extension |
| `(extension path)` | what comes after the last dot, or `nil` |

## Numbers

### fy/math

| | |
| --- | --- |
| `pi`, `e` | constants |
| `(sum list)` | all numbers added up |
| `(clamp n low high)` | the closest number in a range |
| `(sign n)` | 1, 0 or -1 |
| `(power base exponent)`, `(exp n)` | exact for whole numbers, and `e` to the power of `n` |
| `(log n base: nil)` | the natural logarithm, or the one for a base |
| `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `(atan2 y x)` | angles, in radians |

### fy/random

| | |
| --- | --- |
| `(float)` | a number from 0 up to 1, without 1 |
| `(integer start end)` | a whole number, without `end` |
| `(pick list)`, `(shuffle list)` | an item of a list, or all of them in another order |
| `(seed number)` | makes the numbers that follow the same every time |

Don't use these for passwords or keys.

## Tests

### fy/test

```fy
(import fy/test only: [check check-error test])

(define (double n)
  (* n 2))

(test "doubles a number"
  (check (double 4) 8)
  (check (> (double 4) 4)))

(test "refuses text"
  (check-error (double "4") "expected number, found string"))
```

[`fy test`](tools.md#test) runs the tests. When you run the file itself, they do nothing.

| | |
| --- | --- |
| `(test name body ...)` | gives a name to code that only `fy test` runs |
| `(check actual)` | fails unless it is true |
| `(check actual expected)` | fails unless both are equal, and shows them |
| `(check-error body message)` | fails unless the code stops with this message |

## Your computer

The `fy` command has these too. A script inside your own Rust program only has them if you [allow it](../embedding/limits.md#library).

### fy/files

```fy
(import fy/files)

(files.make-folder "notes")
(files.write "notes/shopping.txt" "milk\n")
(files.append "notes/shopping.txt" "eggs")

(print (files.list "notes"))
(print (files.read "notes/shopping.txt"))
```

```output
["shopping.txt"]
milk
eggs
```

| | |
| --- | --- |
| `(read path)`, `(write path text)`, `(append path text)` | the text in a file |
| `(exists? path)`, `(folder? path)` | whether something is there, or is a folder |
| `(list path)` | the names in a folder, in order |
| `(make-folder path)` | makes a folder, and those around it |
| `(copy from to)`, `(rename from to)` | copies or moves |
| `(remove path)` | removes a file or an empty folder |

### fy/process

| | |
| --- | --- |
| `arguments` | what was written after the program's name |
| `(run command & arguments input: "" folder: nil)` | runs a command and waits, giving its `status`, `output` and `error` |
| `(start command & arguments input: "" folder: nil)` | starts a command and goes on without waiting |
| `(read process)` | what a started command wrote since you last asked, its errors included |
| `(running? process)` | whether it is still going, or wrote something you haven't read |
| `(status process)` | what it ended with, or `nil` if it is going or was stopped |
| `(stop process)` | makes it end now |
| `(variable name)` | an environment variable, or `nil` |
| `(exit code)` | stops the program, with 0 if it went well |

`run` is for commands that end soon. Use `start` to do something else in the meantime, or to show the output as it comes:

```text
(import fy/process)
(import fy/time)

(define build (process.start "cargo" "build"))

(while (process.running? build)
  (print (process.read build))
  (time.sleep 0.1))

(print "ended with {(process.status build)}")
```

A command waits when it has written a lot that you haven't read, and goes on if your program ends first.

### fy/time

| | |
| --- | --- |
| `(now)` | the seconds since the start of 1970, in UTC |
| `(date seconds)` | a map with `year`, `month`, `day`, `hour`, `minute`, `second` and `weekday` |
| `(format seconds)` | as text, like `2026-01-31T09:05:00Z` |
| `(sleep seconds)` | waits |
