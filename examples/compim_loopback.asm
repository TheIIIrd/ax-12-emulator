; compim_loopback.asm - Test a COMPIM loop with one request per press.
; PIC12F675, 4 MHz | AX-12
; How: Send A through Z in turn and check the returned byte.
; JP1=PIEZO, JP2=TxD, JP3=LED-Latch, JP4=RxD, JP5=OFF
; Demo: Link COMPIM pins 2 and 3. Use paired ports at 9600 baud, 8N1.
;       Start Proteus, connect AX-12 and run at 1x with sound. Tap S2.
;       High tone means a match. Low tone means failure. See RAM 20h..22h.

; After a timeout, log one late echo in 2Bh and keep waiting.
        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_OFF

result  equ     0x20            ; 00 idle, FF busy, 01 OK, 02 mismatch, 03 timeout, 04 frame
request equ     0x21
reply   equ     0x22
payload equ     0x23
bits    equ     0x24
ticks   equ     0x25
lo      equ     0x26
mid     equ     0x27
hi      equ     0x28
period  equ     0x29
edges   equ     0x2A
late    equ     0x2B
expired equ     0x2C

        org     0
        goto    start
        org     4
        retfie
start
        movlw   7
        movwf   CMCON
        movlw   2
        movwf   GPIO            ; GP1 high, GP0 low
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00111100'
        movwf   TRISIO
        bcf     OPTION_REG, 7   ; Pull up GP5
        bcf     STATUS, RP0
        clrf    late
        clrf    result
        clrf    reply
        movlw   'A'-1
        movwf   request
release_key
        btfss   GPIO, 3
        goto    release_key
press_key
        btfsc   GPIO, 3
        goto    press_key
; Only the immediately preceding timeout can explain a stale echo.
        clrf    late
        clrf    expired
        movf    result, w
        xorlw   3
        btfss   STATUS, Z
        goto    advance
        movf    request, w
        movwf   expired
advance
        incf    request, f
        movlw   'Z'+1
        xorwf   request, w
        btfsc   STATUS, Z
        goto    wrap
        goto    probe
wrap
        movlw   'A'
        movwf   request
; Mark the request busy and discard the previous reply.
probe
        movlw   0xFF
        movwf   result
        clrf    reply
        movf    request, w
        call    send
        clrf    lo
        clrf    mid
        movlw   .5
        movwf   hi
; Count down while GP5 is idle. Stop waiting after about 1.64 s.
wait_rx
        btfss   GPIO, 5
        goto    check_start
        decfsz  lo, f
        goto    wait_rx
        decfsz  mid, f
        goto    wait_rx
        decfsz  hi, f
        goto    wait_rx
        movlw   3
        goto    fail
; Reject a short low pulse by checking the middle of the start bit.
check_start
        movlw   .15
        call    wait_n
        btfsc   GPIO, 5
        goto    bad_frame
        movlw   .8
        movwf   bits
; Sample GP5 once per bit. Rotate the first bit into bit 0 over eight reads.
read_bit
        call    delay
        bcf     STATUS, C
        btfsc   GPIO, 5
        bsf     STATUS, C
        rrf     reply, f
        nop
        nop
        decfsz  bits, f
        goto    read_bit
        call    delay
        nop
        nop
        btfss   GPIO, 5
        goto    bad_frame
; Keep the remaining timeout budget. Never skip a second frame.
        movf    expired, w
        btfsc   STATUS, Z
        goto    compare
        xorwf   reply, w
        btfss   STATUS, Z
        goto    compare
        movf    reply, w
        movwf   late
        clrf    expired
        clrf    reply
        goto    wait_rx
compare
        movf    request, w
        xorwf   reply, w
        movlw   2
        btfss   STATUS, Z
        goto    fail
        movlw   1
        movwf   result
        movlw   .5
        movwf   period
        movlw   .240
        goto    tone
bad_frame
        movlw   4
fail
        movwf   result
        movlw   .20
        movwf   period
        movlw   .80
; W counts edges. A longer half-period gives a lower pitch.
tone
        movwf   edges
toggle
        movlw   1
        xorwf   GPIO, f
        movf    period, w
        movwf   lo
half_wave
        call    delay
        decfsz  lo, f
        goto    half_wave
        decfsz  edges, f
        goto    toggle
        goto    release_key

; Send a low start bit, eight bits LSB first and a high stop bit.
send
        movwf   payload
        movlw   .8
        movwf   bits
        bcf     GPIO, 1
        nop
        nop
        nop
        nop
next
        call    delay
        movlw   0
        rrf     payload, f
        btfsc   STATUS, C
        movlw   2
        movwf   GPIO
        nop
        decfsz  bits, f
        goto    next
        call    delay
        nop
        nop
        nop
        nop
        nop
        bsf     GPIO, 1
        call    delay
        nop
        nop
        nop
        nop
        nop
        nop
        nop
        nop
        nop
        return

; The loop and caller padding together set the 9600 baud timing.
delay
        movlw   .30
wait_n
        movwf   ticks
waitbit
        decfsz  ticks, f
        goto    waitbit
        return
        end
