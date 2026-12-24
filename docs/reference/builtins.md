# Built-in functions

The list or string always comes first, so these all fit in a `->` pipeline. The one exception is `cons`.

## Lists

| | |
| --- | --- |
| `(append & lists)` | joins lists together |
| `(any? list test)`, `(all? list test)` | whether some, or every, item passes |
| `(cons item list)` | puts an item on the front |
| `(drop list n)`, `(take list n)` | without the first `n`, or only them |
| `(filter list test)` | the items that pass |
| `(find list test)` | the first that passes, or `nil` |
| `(first list)`, `(rest list)` | the first item, and the others |
| `(fold list start combine)` | combines all items, from the left |
| `(map list change)` | changes every item |
| `(range start end)` | whole numbers, without `end` |
| `(reverse list)` | backwards |
| `(sort list)`, `(sort-by list key)` | in order, keeping ties as they were |
| `(zip a b)` | pairs items up |

## Maps

| | |
| --- | --- |
| `(get map key)`, `(get map key default)` | reads a key, or a position in a list |
| `(put map key value)`, `(remove map key)` | a changed copy |
| `(keys map)`, `(values map)`, `(entries map)` | as lists |

## Lists, maps and strings

| | |
| --- | --- |
| `(contains? collection item)` | looks for an item, a key or some text |
| `(empty? collection)` | whether nothing is in it |
| `(length collection)` | items, entries or characters |

## Strings

| | |
| --- | --- |
| `(characters text)`, `(words text)` | as a list |
| `(join list separator)`, `(split text separator)` | to and from a list |
| `(lowercase text)`, `(uppercase text)` | changes the case |
| `(parse-number text)` | reads a number |
| `(replace text from to)` | replaces every match |
| `(slice text start end)` | part of it, counted in characters |
| `(starts-with? text part)`, `(ends-with? text part)` | checks an end |
| `(string & values)` | joins values as text |
| `(trim text)` | without space at the ends |

## Numbers

| | |
| --- | --- |
| `+` `-` `*` `/` | arithmetic, with `/` giving a float |
| `(div a b)`, `(mod a b)` | whole division, and what is left |
| `<` `>` `<=` `>=` `=` | compare two or more |
| `(abs n)`, `(sqrt n)` | size, and square root |
| `(floor n)`, `(ceiling n)`, `(round n)` | to a whole number |
| `(max & numbers)`, `(min & numbers)` | the largest and smallest |

## Everything else

| | |
| --- | --- |
| `(print & values)` | writes a line |
| `(read-line)` | reads the next line of input, or `nil` when there are no more |
| `(error message)`, `(raise value)` | stops with an error |
| `(not value)` | `true` for `false` and `nil` |
| `(symbol text)` | makes a symbol |
| `number?` `integer?` `float?` `string?` `symbol?` `boolean?` `nil?` `list?` `map?` `function?` | asks what a value is |
