;;! target = "x86_64"
;;! test = "compile"
;;! flags = ["-Winterrupt-page=y"]

(module
  ;; The loop must keep a check of its own.
  (func (loop (br 0)))

  ;; As must each of two consecutive loops.
  (func (param i32)
    (loop (local.set 0 (i32.sub (local.get 0) (i32.const 1))) (br_if 0 (local.get 0)))
    (loop (local.set 0 (i32.add (local.get 0) (i32.const 1))) (br_if 0 (local.get 0)))))
;; wasm[0]::function[0]:
;;       pushq   %rbp
;;       movq    %rsp, %rbp
;;       movq    0x18(%rdi), %rsi
;;       movq    %rsi, %r11
;;       movq    (%r11), %r10
;;       movq    %rsi, %r11
;;       movq    (%r11), %r10
;;       jmp     0xe
;;
;; wasm[0]::function[1]:
;;       pushq   %rbp
;;       movq    %rsp, %rbp
;;       movq    0x18(%rdi), %rax
;;       movq    %rax, %r11
;;       movq    (%r11), %r10
;;       movq    %rax, %r11
;;       movq    (%r11), %r10
;;       subl    $1, %edx
;;       testl   %edx, %edx
;;       jne     0x2e
;;   3f: movq    %rax, %r11
;;       movq    (%r11), %r10
;;       addl    $1, %edx
;;       testl   %edx, %edx
;;       jne     0x3f
;;   53: movq    %rbp, %rsp
;;       popq    %rbp
;;       retq
