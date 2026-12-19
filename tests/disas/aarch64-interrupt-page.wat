;;! target = "aarch64"
;;! test = "compile"
;;! flags = ["-Winterrupt-page=y"]

(module (func (loop (br 0))))
;; wasm[0]::function[0]:
;;       stp     x29, x30, [sp, #-0x10]!
;;       mov     x29, sp
;;       ldr     x4, [x2, #0x18]
;;       ldar    x5, [x4]
;;       ldar    x5, [x4]
;;       b       #0x10
