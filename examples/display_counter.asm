; display_counter.asm - Count from 0 to 9 on the seven-segment display.
; PIC12F675, 4 MHz | AX-12
; How: Look up each digit and shift its segment mask into the 74HC595.
; JP1=S1, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=7-SEG
; Demo: Run. Press and release S1 to add, S3 to subtract or S2 to clear.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_OFF

value   equ     0x20
count   equ     0x21
digit   equ     0x22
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
        clrf    digit
show
        movf    digit, w
        call    segments
        call    shift
; The keys are active low. Check reset before either count key.
wait_key
        bcf     STATUS, RP0
        btfss   GPIO, 3
        goto    clear
        btfss   GPIO, 0
        goto    up
        btfsc   GPIO, 5
        goto    wait_key
        decf    digit, f
        btfsc   digit, 7
        goto    wrap
        goto    release
; Subtracting one from zero wraps the digit to nine.
wrap
        movlw   .9
        movwf   digit
        goto    release
up
        incf    digit, f
        movlw   .10
        subwf   digit, w
        btfss   STATUS, Z
        goto    release
clear
        clrf    digit
; Wait for all three inputs to go high so a held key counts once.
release
        bcf     STATUS, RP0
        movf    GPIO, w
        andlw   b'00101001'
        xorlw   b'00101001'
        btfss   STATUS, Z
        goto    release
        goto    show
; Use the digit as an index into the segment table.
segments
        addwf   PCL, f
        retlw   0x3f
        retlw   0x06
        retlw   0x5b
        retlw   0x4f
        retlw   0x66
        retlw   0x6d
        retlw   0x7d
        retlw   0x07
        retlw   0x7f
        retlw   0x6f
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
