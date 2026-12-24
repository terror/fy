(import host/bug)

(define (fly time x y)
  (define near (- 1.5 (/ (+ (abs (- bug.x x)) (abs (- bug.y y))) 50)))
  (bug.toward x (+ y (* 14 (sin (+ time bug.id)))))
  (set! bug.speed 24)
  (set! bug.glow (max 0.1 (min 1.0 near))))
