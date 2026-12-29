(export date format now sleep)

(define day 86400)

(define weekdays
  ["Monday"
   "Tuesday"
   "Wednesday"
   "Thursday"
   "Friday"
   "Saturday"
   "Sunday"])

; the date and time in UTC, from seconds since 1970
(define (date seconds)
  (define whole (floor seconds))
  (define days (div whole day))
  (define left (mod whole day))
  (define shifted (+ days 719468))
  (define era (div shifted 146097))
  (define day-of-era (mod shifted 146097))
  (define year-of-era
    (div
      (- (+ day-of-era (div day-of-era 36524))
        (div day-of-era 1460)
        (div day-of-era 146096))
      365))
  (define day-of-year
    (- day-of-era
      (- (+ (* 365 year-of-era) (div year-of-era 4))
        (div year-of-era 100))))
  (define shifted-month (div (+ (* 5 day-of-year) 2) 153))
  (define month
    (if (< shifted-month 10) (+ shifted-month 3) (- shifted-month 9)))
  {year: (+ year-of-era (* era 400) (if (<= month 2) 1 0))
   month:
   day: (+ (- day-of-year (div (+ (* 153 shifted-month) 2) 5)) 1)
   hour: (div left 3600)
   minute: (div (mod left 3600) 60)
   second: (mod left 60)
   weekday: (get weekdays (mod (+ days 3) 7))})

; a time as text, like `2026-01-31T09:05:00Z`
(define (format seconds)
  (define time (date seconds))
  (string
    (pad time.year 4)
    "-"
    (pad time.month 2)
    "-"
    (pad time.day 2)
    "T"
    (pad time.hour 2)
    ":"
    (pad time.minute 2)
    ":"
    (pad time.second 2)
    "Z"))

; the seconds since the start of 1970, in UTC
(define (now)
  (read-clock))

(define (pad number width)
  (let loop (text (string number))
    (if (< (length text) width) (loop (string "0" text)) text)))

; waits for some seconds
(define (sleep seconds)
  (pause seconds))
