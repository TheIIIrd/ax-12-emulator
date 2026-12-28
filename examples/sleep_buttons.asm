; sleep_buttons.asm - Wake on a button change.
; PIC12F675, 4 MHz | AX-12
; How: GP0 and GP5 changes wake the PIC. The LEDs follow the keys.
; JP1=S1, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run. Hold S1 for D0 or S3 for D7. Release to turn each LED off.
;       Check SLEEP between changes in the status bar.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

value   equ     0x20
count   equ     0x21
keys    equ     0x22
        org     0
        goto    start
        org     4
        retfie

start
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00101001'
        movwf   TRISIO
        movlw   b'00100001'     ; Watch GP0 and GP5
        movwf   IOC
        bcf     STATUS, RP0
        movlw   7
        movwf   CMCON
        clrf    GPIO
        movlw   b'00001000'     ; GPIE on, GIE off
        movwf   INTCON
; Save one input sample so both LEDs reflect the same instant.
sample
        bcf     STATUS, RP0
        movf    GPIO, w
        movwf   keys
        clrf    value
        btfss   keys, 0
        bsf     value, 0        ; S1 drives D0
        btfss   keys, 5
        bsf     value, 7        ; S3 drives D7
        call    shift
        bcf     STATUS, RP0
        movf    GPIO, w         ; Check for changes during shift
        xorwf   keys, w
        andlw   b'00100001'
        btfss   STATUS, Z
        goto    sample
        bcf     INTCON, GPIF
; GIE is clear. Wake here without branching to the interrupt vector.
        sleep
        nop
        goto    sample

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
