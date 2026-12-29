(export append copy exists? folder? list make-folder read remove rename write)

; adds text to the end of a file, and makes the file if it isn't there
(define (append path text)
  (append-file path text))

; copies a file
(define (copy from to)
  (copy-file from to))

; whether there is a file or a folder
(define (exists? path)
  (is-there path))

; whether it is a folder
(define (folder? path)
  (is-folder path))

; the names of what is in a folder, in order
(define (list path)
  (list-folder path))

; makes a folder, and the folders around it
(define (make-folder path)
  (create-folder path))

; the text in a file
(define (read path)
  (read-file path))

; removes a file or an empty folder
(define (remove path)
  (remove-path path))

; gives a file or a folder another path
(define (rename from to)
  (rename-path from to))

; replaces what is in a file, and makes the file if it isn't there
(define (write path text)
  (write-file path text))
