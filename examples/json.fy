(struct ParseError message)

(define (skip-space input)
  (match input
    [(or " " "\n" "\t") & rest] => (skip-space rest)
    _ => input))

(define (read-string input text)
  (match input
    ["\"" & rest] => [text rest]
    ["\\" "n" & rest] => (read-string rest "{text}\n")
    ["\\" character & rest] => (read-string rest "{text}{character}")
    [character & rest] => (read-string rest "{text}{character}")
    [] => (raise (ParseError "string is never closed"))))

(define (read-number input text)
  (match input
    [(when character (contains? "0123456789.-" character)) & rest] =>
      (read-number rest "{text}{character}")
    _ => [(parse-number text) input]))

(define (read-list input items)
  (match (skip-space input)
    ["]" & rest] => [(reverse items) rest]
    ["," & rest] => (read-list rest items)
    input =>
      (begin
        (define [item rest] (read-value input))
        (read-list rest (cons item items)))))

(define (read-map input map)
  (match (skip-space input)
    ["}" & rest] => [map rest]
    ["," & rest] => (read-map rest map)
    ["\"" & input] =>
      (begin
        (define [key after] (read-string input ""))
        (define [value rest] (read-value (skip-colon after)))
        (read-map rest (put map key value)))
    _ => (raise (ParseError "expected a key"))))

(define (skip-colon input)
  (match (skip-space input)
    [":" & rest] => rest
    _ => (raise (ParseError "expected a colon"))))

(define (read-value input)
  (match (skip-space input)
    ["\"" & rest] => (read-string rest "")
    ["[" & rest] => (read-list rest [])
    ["\{" & rest] => (read-map rest {})
    ["t" "r" "u" "e" & rest] => [true rest]
    ["f" "a" "l" "s" "e" & rest] => [false rest]
    ["n" "u" "l" "l" & rest] => [nil rest]
    [] => (raise (ParseError "unexpected end"))
    input => (read-number input "")))

(define (parse-json text)
  (define [value _] (read-value (characters text)))
  value)

(define project
  (parse-json
    r#"{"name": "fy", "tags": ["lisp", "rust"], "stars": 12, "owner": {"id": 7}}"#))

(print project.name project.stars project.owner.id)
(print project.tags)

(print
  (try (parse-json r#"{"name" 1}"#)
    (catch
      (ParseError message:) => "error: {message}")))
