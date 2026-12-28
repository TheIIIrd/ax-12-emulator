; reset_counter.asm - Count external resets on the LEDs.
; PIC12F675, 4 MHz | AX-12
; How: Use the power-on flag to decide when to clear the RAM counter.
; JP1=S1, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run. Press and release S2 (RESET). Expect one more count.
;       Reload the firmware to start again at zero.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

value   equ     0x20
count   equ     0x21
resets  equ     0x22

        org     0
        goto    start
        org     4
        retfie

start
        bsf     STATUS, RP0
        btfsc   PCON, NOT_POR
        goto    warm
        bsf     PCON, NOT_POR   ; Mark the first power-up
        bcf     STATUS, RP0
        clrf    resets
        goto    setup
; MCLR leaves the previous count in general-purpose RAM.
warm
        bcf     STATUS, RP0
        incf    resets, f       ; Count MCLR events
setup
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00101001'    ; GP1, GP2 and GP4 are outputs
        movwf   TRISIO
        bcf     STATUS, RP0
        movlw   0x07
        movwf   CMCON
        clrf    GPIO
        movf    resets, w
        call    shift
hold
        goto    hold

; Send the most significant bit first on GP1. GP4 clocks each bit.
shift
        bcf     STATUS, RP0
        movwf   value
        movlw   .8
        movwf   count
next_bit
        bcf     GPIO, 1
        btfsc   value, 7
        bsf     GPIO, 1
        bsf     GPIO, 4
        bcf     GPIO, 4
        rlf     value, f
        decfsz  count, f
        goto    next_bit
; Latch all eight outputs together after the last clock.
        bsf     GPIO, 2
        bcf     GPIO, 2
        return
        end
