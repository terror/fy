(import host/window)

(define (press)
  (update! window.count + 1)
  (set! window.hue (* 47 window.count))
  (set! window.title "pressed {window.count} times"))
