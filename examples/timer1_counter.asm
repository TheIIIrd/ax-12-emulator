; timer1_counter.asm - Count S3 releases with Timer1.
; PIC12F675, 4 MHz | AX-12
; How: The rising edge on GP5 clocks Timer1. LEDs show the low byte.
; JP1=S1, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run. Hold S3, then release it. Expect 01, 02, 03 in hex.
;       Watch TMR1H increment when TMR1L rolls over.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

value   equ     0x20
count   equ     0x21
last    equ     0x22
        org     0
        goto    start
        org     4
        retfie

start
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00101001'
        movwf   TRISIO
        bcf     STATUS, RP0
        movlw   7
        movwf   CMCON
        clrf    GPIO
        clrf    T1CON
        clrf    TMR1H
        clrf    TMR1L
        movlw   b'00000011'     ; External T1CKI, 1:1
        movwf   T1CON
show
        movf    TMR1L, w
        movwf   last
        movwf   value
        call    shift
; Update the latch only when the low byte changes.
poll
        bcf     STATUS, RP0
        movf    TMR1L, w
        xorwf   last, w
        btfsc   STATUS, Z
        goto    poll
        goto    show

; Send the most significant bit first on GP1. GP4 clocks each bit.
shift
        bcf     STATUS, RP0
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
