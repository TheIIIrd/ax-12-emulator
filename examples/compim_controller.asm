; compim_controller.asm - Control the LEDs on a second PIC.
; PIC12F675, 4 MHz | AX-12
; How: Send 1, 2 or 3. The reply confirms the command and reports B1.
; JP1=PIEZO, JP2=TxD, JP3=LED-Latch, JP4=RxD, JP5=OFF
; Demo: Remove the loop wire. Run compim_node.hex in Proteus.
;       Connect paired ports at 9600 baud, 8N1. Run at 1x with sound.
;       Tap S2 for D1, D2, then both off. Hold B1 during a request
;       for 500 Hz instead of 1 kHz. A 250 Hz tone means failure.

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
nextcmd equ     0x2B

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
        clrf    result
        clrf    reply
        clrf    request
        movlw   '1'
        movwf   nextcmd
release_key
        btfss   GPIO, 3
        goto    release_key
press_key
        btfsc   GPIO, 3
        goto    press_key
        movf    nextcmd, w
        movwf   request         ; Retry the same state on failure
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
        ; Require A/B/C or a/b/c. A wire echo is not an ACK.
        movf    reply, w
        andlw   0xDF
        addlw   0xF0            ; 'A' -> '1'
        xorwf   request, w
        movlw   2
        btfss   STATUS, Z
        goto    fail
; Advance only after a matching reply. Wrap command 3 back to 1.
        incf    nextcmd, f
        movlw   '4'
        xorwf   nextcmd, w
        btfss   STATUS, Z
        goto    confirmed
        movlw   '1'
        movwf   nextcmd
confirmed
        movlw   1
        movwf   result
        movlw   .5              ; Released: 1 kHz
        btfsc   reply, 5
        movlw   .10             ; Pressed: 500 Hz
        movwf   period
        movlw   .160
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
