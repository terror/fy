(export parse write)

; the value that some JSON stands for
(define (parse text)
  (parse-json text))

; a value as JSON, over several lines if `indent:` is more than 0
(define (write value indent: 0)
  (write-json value indent))
