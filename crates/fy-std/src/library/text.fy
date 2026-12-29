(export
  capitalize
  center
  fixed
  indent
  index
  lines
  pad-left
  pad-right
  repeat
  trim-left
  trim-right)

; a text with a capital at the start
(define (capitalize text)
  (if (empty? text)
    text
    (string (uppercase (slice text 0 1)) (slice text 1 (length text)))))

; puts the same on both sides until a text has this many characters
(define (center text width fill: " ")
  (define missing (max 0 (- width (length text))))
  (define left (div missing 2))
  (string (repeat fill left) text (repeat fill (- missing left))))

; a number with this many decimals
(define (fixed number decimals)
  (fixed-text number decimals))

; puts something in front of every line
(define (indent text prefix)
  (join
    (map (lines text)
      (fn (line) (string prefix line)))
    "\n"))

; where a part of a text starts, or `nil`
(define (index text part)
  (find-text text part))

; the lines of a text
(define (lines text)
  (split-lines text))

; fills up the left side until a text has this many characters
(define (pad-left text width fill: " ")
  (string (repeat fill (- width (length text))) text))

; fills up the right side until a text has this many characters
(define (pad-right text width fill: " ")
  (string text (repeat fill (- width (length text)))))

; a text this many times
(define (repeat text count)
  (join
    (map (range 0 count)
      (fn (_) text))
    ""))

; without space at the start
(define (trim-left text)
  (trim-start text))

; without space at the end
(define (trim-right text)
  (trim-end text))
