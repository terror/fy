(export find find-all groups matches? positions replace split)

; the first part of a text that matches, or `nil`
(define (find text pattern)
  (match (regex-groups text pattern)
    nil => nil
    [found & _] => found))

; every part of a text that matches
(define (find-all text pattern)
  (regex-all text pattern))

; the first match and each of its groups, or `nil`
(define (groups text pattern)
  (regex-groups text pattern))

; whether some part of a text matches
(define (matches? text pattern)
  (regex-matches text pattern))

; where each match starts and ends, counted in characters
(define (positions text pattern)
  (regex-positions text pattern))

; replaces every match, where `$1` stands for the first group
(define (replace text pattern to)
  (regex-replace text pattern to))

; the parts of a text between the matches
(define (split text pattern)
  (regex-split text pattern))
