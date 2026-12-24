(import host/bug)

(define (fly time x y)
  (set! bug.speed 45)
  (bug.toward bug.home-x bug.home-y)
  (set! bug.glow (+ 0.7 (* 0.3 (sin (+ (* time 4) bug.id))))))
