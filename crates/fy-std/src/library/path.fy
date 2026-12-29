(export extension folder join name stem)

; what comes after the last dot of a name, or `nil`
(define (extension path)
  (path-extension path))

; the path of the folder around it, or `nil`
(define (folder path)
  (path-folder path))

; one path out of several parts
(define (join first & rest)
  (fold rest first join-path))

; the last part of a path, or `nil`
(define (name path)
  (path-name path))

; the last part of a path without its extension, or `nil`
(define (stem path)
  (path-stem path))
