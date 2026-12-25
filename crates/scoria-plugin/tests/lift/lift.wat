;; A guest that hands the host more than it holds: lists whose entries all
;; point at one 1 MiB string, and single strings of many MiB, out of 24 MiB
;; of memory. Written by hand because no bindings generator makes an answer
;; that aliases itself. `../lift.rs` says what the host makes of it.
;;
;; What to do is spelled in the text the host passes in -- a command's id, a
;; code block's source, a file's name: a letter, `-` and a number N, for
;;   s-N  suggest.open with N items     m-N  vault.modify, path and text N MiB each
;;   d-N  data.save of N MiB            n-N  a notice of N MiB
;;   e-N  an error message of N MiB     t-N  a settings tab of N rows from now on
;;   b-N  a menu of N rows (a file of any other name has one good row)
;;   w-N  vault.modify of the files x, xx, xxx ... to N of them, 2 MiB of text
;;        each, whatever it is answered
;;   o-N  an answer of N MiB, where one is asked for (a code block's Markdown)
;; `commands` and `code-blocks` are told nothing, so a test turns the 0 of
;; `mode:0` in the component's bytes to 1 or 2 for a long list from one of them.
(module
  (import "scoria:plugin/vault@0.1.0" "modify" (func $modify (param i32 i32 i32 i32 i32)))
  (import "scoria:plugin/data@0.1.0" "save" (func $save (param i32 i32 i32)))
  (import "scoria:plugin/workspace@0.1.0" "notice" (func $notice (param i32 i32)))
  (import "scoria:plugin/suggest@0.1.0" "open"
    (func $open (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
  (memory (export "memory") 384)
  ;; Below 4 KiB: constants. 4 KiB: the answer being returned. 8 KiB: a host
  ;; call's answer. 64 KiB to 512 KiB: lists. 512 KiB to 1 MiB: what the host
  ;; passes in. From 1 MiB, 20 MiB of `x`.
  (data (i32.const 16) "mode:0")
  (data (i32.const 32) "row")
  ;; The commands' ids, five bytes each.
  (data (i32.const 64) "s-008s-064s-100s-200m-020m-003d-020n-020e-020t-008t-064w-010w-040")
  (global $tab (mut i32) (i32.const 0))
  (global $free (mut i32) (i32.const 524288))
  (func $start (memory.fill (i32.const 1048576) (i32.const 120) (i32.const 20971520)))
  (start $start)
  (func (export "cabi_realloc") (param $old i32) (param $was i32) (param $align i32) (param $size i32)
    (result i32) (local $at i32)
    (local.set $at (i32.and (i32.add (global.get $free) (i32.const 7)) (i32.const -8)))
    (global.set $free (i32.add (local.get $at) (local.get $size)))
    (if (i32.gt_u (global.get $free) (i32.const 1048576)) (then unreachable))
    (local.get $at))
  ;; The string at `at`: `len` bytes of x, or "row".
  (func $xs (param $at i32) (param $len i32)
    (i32.store (local.get $at) (i32.const 1048576))
    (i32.store offset=4 (local.get $at) (local.get $len)))
  (func $row (param $at i32)
    (i32.store (local.get $at) (i32.const 32))
    (i32.store offset=4 (local.get $at) (i32.const 3)))
  ;; `n` records of `size` bytes where the lists go, each zero but for the
  ;; strings "row" at 0 and 1 MiB of x at 8.
  (func $list (param $n i32) (param $size i32) (local $at i32)
    (memory.fill (i32.const 65536) (i32.const 0) (i32.const 458752))
    (local.set $at (i32.const 65536))
    (block $done (loop $next
      (br_if $done (i32.eqz (local.get $n)))
      (call $row (local.get $at))
      (call $xs (i32.add (local.get $at) (i32.const 8)) (i32.const 1048576))
      (local.set $at (i32.add (local.get $at) (local.get $size)))
      (local.set $n (i32.sub (local.get $n) (i32.const 1)))
      (br $next))))
  ;; The answer that is the list of `n` where the lists go.
  (func $answer (param $n i32) (result i32)
    (i32.store (i32.const 4096) (i32.const 65536))
    (i32.store (i32.const 4100) (local.get $n))
    (i32.const 4096))
  ;; The number spelled from `at`, no further than `end`.
  (func $number (param $at i32) (param $end i32) (result i32) (local $n i32) (local $c i32)
    (block $done (loop $next
      (br_if $done (i32.ge_u (local.get $at) (local.get $end)))
      (local.set $c (i32.sub (i32.load8_u (local.get $at)) (i32.const 48)))
      (br_if $done (i32.gt_u (local.get $c) (i32.const 9)))
      (local.set $n (i32.add (i32.mul (local.get $n) (i32.const 10)) (local.get $c)))
      (local.set $at (i32.add (local.get $at) (i32.const 1)))
      (br $next)))
    (local.get $n))
  ;; Does what the text says and answers `ok`, or the error of `e-N`.
  (func $act (param $at i32) (param $len i32) (result i32)
    (local $do i32) (local $n i32) (local $mib i32) (local $file i32)
    (memory.fill (i32.const 4096) (i32.const 0) (i32.const 16))
    (local.set $do (i32.load8_u (local.get $at)))
    (local.set $n (call $number
      (i32.add (local.get $at) (i32.const 2)) (i32.add (local.get $at) (local.get $len))))
    (local.set $mib (i32.mul (local.get $n) (i32.const 1048576)))
    (if (i32.eq (local.get $do) (i32.const 115)) (then ;; s
      (call $list (local.get $n) (i32.const 16))
      (call $open (i32.const 32) (i32.const 3) (i32.const 0) (i32.const 0)
        (i32.const 0) (i32.const 0) (i32.const 65536) (local.get $n) (i32.const 8192))))
    (if (i32.eq (local.get $do) (i32.const 109)) (then ;; m
      (call $modify (i32.const 1048576) (local.get $mib)
        (i32.const 1048576) (local.get $mib) (i32.const 8192))))
    (if (i32.eq (local.get $do) (i32.const 100)) (then ;; d
      (call $save (i32.const 1048576) (local.get $mib) (i32.const 8192))))
    (if (i32.eq (local.get $do) (i32.const 110)) (then ;; n
      (call $notice (i32.const 1048576) (local.get $mib))))
    (if (i32.eq (local.get $do) (i32.const 116)) (then ;; t
      (global.set $tab (local.get $n))))
    (if (i32.eq (local.get $do) (i32.const 119)) (then ;; w
      (block $done (loop $next
        (br_if $done (i32.eq (local.get $file) (local.get $n)))
        (local.set $file (i32.add (local.get $file) (i32.const 1)))
        (call $modify (i32.const 1048576) (local.get $file)
          (i32.const 1048576) (i32.const 2097152) (i32.const 8192))
        (global.set $free (i32.const 524288))
        (br $next)))))
    (if (i32.eq (local.get $do) (i32.const 111)) (then ;; o
      (call $xs (i32.const 4100) (local.get $mib))))
    (if (i32.eq (local.get $do) (i32.const 101)) (then ;; e
      (i32.store8 (i32.const 4096) (i32.const 1))
      (call $xs (i32.const 4100) (local.get $mib))))
    (global.set $free (i32.const 524288))
    (i32.const 4096))
  (func (export "commands") (result i32) (local $ix i32) (local $at i32)
    (if (i32.eq (i32.load8_u (i32.const 21)) (i32.const 49)) (then
      (call $list (i32.const 64) (i32.const 20))
      (return (call $answer (i32.const 64)))))
    (memory.fill (i32.const 65536) (i32.const 0) (i32.const 4096))
    (block $done (loop $next
      (br_if $done (i32.eq (local.get $ix) (i32.const 13)))
      (local.set $at (i32.add (i32.const 65536) (i32.mul (local.get $ix) (i32.const 20))))
      (i32.store (local.get $at) (i32.add (i32.const 64) (i32.mul (local.get $ix) (i32.const 5))))
      (i32.store offset=4 (local.get $at) (i32.const 5))
      (call $row (i32.add (local.get $at) (i32.const 8)))
      (local.set $ix (i32.add (local.get $ix) (i32.const 1)))
      (br $next)))
    (call $answer (i32.const 13)))
  (func (export "code-blocks") (result i32)
    (if (i32.eq (i32.load8_u (i32.const 21)) (i32.const 50)) (then
      ;; Two strings to a record: every second one is x.
      (call $list (i32.const 64) (i32.const 16))
      (return (call $answer (i32.const 128)))))
    (call $row (i32.const 65536))
    (call $answer (i32.const 1)))
  (func (export "check") (param i32 i32 i32 i32 i32) (result i32) (i32.const 1))
  (func (export "run") (param i32 i32 i32 i32 i32) (result i32)
    (call $act (local.get 0) (local.get 1)))
  (func (export "process") (param i32 i32 i32 i32 i32 i32) (result i32)
    (call $act (local.get 2) (local.get 3)))
  ;; What the last event of the batch says: events are 20 bytes, a path at 4.
  (func (export "scoria:plugin/events@0.1.0#handle") (param i32 i32) (result i32)
    (local.set 0 (i32.add (local.get 0)
      (i32.mul (i32.sub (local.get 1) (i32.const 1)) (i32.const 20))))
    (call $act (i32.load offset=4 (local.get 0)) (i32.load offset=8 (local.get 0))))
  (func (export "scoria:plugin/settings@0.1.0#display") (result i32)
    (call $list (global.get $tab) (i32.const 72))
    (call $answer (global.get $tab)))
  (func (export "scoria:plugin/settings@0.1.0#change") (param i32 i32 i32 i64 i32) (result i32)
    (call $act (local.get 0) (local.get 1)))
  (func (export "scoria:plugin/menus@0.1.0#items") (param i32 i32 i32 i32 i32 i64 i64)
    (result i32) (local $n i32)
    (global.set $free (i32.const 524288))
    (if (i32.eq (i32.load8_u (local.get 1)) (i32.const 98)) (then ;; b
      (local.set $n (call $number
        (i32.add (local.get 1) (i32.const 2)) (i32.add (local.get 1) (local.get 2))))
      (call $list (local.get $n) (i32.const 36))
      (return (call $answer (local.get $n)))))
    (call $list (i32.const 1) (i32.const 36))
    (call $row (i32.const 65544))
    (call $answer (i32.const 1)))
  (func (export "scoria:plugin/menus@0.1.0#click") (param i32 i32 i32 i32 i32 i64 i64 i32 i32)
    (result i32)
    (call $act (local.get 7) (local.get 8)))
  (func (export "scoria:plugin/suggest-handler@0.1.0#choose") (param i32 i32 i32 i32) (result i32)
    (call $act (local.get 2) (local.get 3))))
