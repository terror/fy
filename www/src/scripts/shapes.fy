(struct Circle radius)
(struct Rect width height)

(define (area shape)
  (match shape
    (Circle r) => (* 3.14 r r)
    (Rect w h) => (* w h)))

(for (shape [(Circle 2) (Rect 3 4)])
  (print "{shape} has area {(area shape)}"))
