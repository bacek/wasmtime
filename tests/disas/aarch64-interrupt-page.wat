;;! target = "aarch64"
;;! test = "compile"
;;! flags = ["-Winterrupt-page=y"]

(module (func (loop (br 0))))
;; wasm[0]::function[0]:
;;       stp     x29, x30, [sp, #-0x10]!
;;       mov     x29, sp
;;       ldr     x6, [x2, #0x18]
;;       mov     x0, x2
;;       mov     x10, x6
;;       ldr     x9, [x10]
;;       mov     x10, x6
;;       ldr     x9, [x10]
;;       b       #0x18
