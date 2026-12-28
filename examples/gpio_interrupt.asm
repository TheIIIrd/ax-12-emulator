; gpio_interrupt.asm - Count both edges of S3 separately.
; PIC12F675, 4 MHz | AX-12
; How: GP5 changes trigger an interrupt. Each counter uses four LEDs.
; JP1=S1, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run. Hold S3 for 0x01, then release it for 0x11.
;       D3..D0 show presses and D7..D4 show releases, modulo 16.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

downs   equ     0x20
ups     equ     0x21
saved_w equ     0x22
saved_s equ     0x23
value   equ     0x24
count   equ     0x25
last    equ     0x26

        org     0
        goto    start
        org     4
; Save W and STATUS before testing the active-low input.
isr
        movwf   saved_w
        swapf   STATUS, w
        movwf   saved_s
        bcf     STATUS, RP0
        movf    GPIO, w         ; End the mismatch
        bcf     INTCON, GPIF
        andlw   b'00100000'
        btfss   STATUS, Z
        goto    released
        incf    downs, f
        goto    restore
released
        incf    ups, f
; SWAPF restores W without changing the saved flags.
restore
        swapf   saved_s, w
        movwf   STATUS
        swapf   saved_w, f
        swapf   saved_w, w
        retfie

start
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00101001'
        movwf   TRISIO
        movlw   b'00100000'
        movwf   IOC
        bcf     STATUS, RP0
        movlw   7
        movwf   CMCON
        clrf    GPIO
        clrf    downs
        clrf    ups
        clrf    value
        clrf    last
        call    shift
        bcf     STATUS, RP0
        movf    GPIO, w
        movlw   b'10001000'     ; GIE and GPIE
        movwf   INTCON
; Pack the two low nibbles and skip unchanged patterns.
poll
        movf    downs, w
        andlw   0x0F
        movwf   value
        swapf   ups, w
        andlw   0xF0
        iorwf   value, f
        movf    value, w
        xorwf   last, w
        btfsc   STATUS, Z
        goto    poll
        movf    value, w
        movwf   last
        call    shift
        goto    poll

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
