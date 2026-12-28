; comparator_leds.asm - Compare VR1 with a 2.5 V threshold.
; PIC12F675, 4 MHz | AX-12
; How: CVREF drives VIN+, GP0 drives VIN-. Read COUT in CMCON.
; JP1=Ain, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run. Set VR1 to 2000 mV for D0, then 3000 mV for D7.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

value   equ     0x20
count   equ     0x21
        org     0
        goto    start
        org     4
        retfie

start
        clrf    GPIO
        bsf     STATUS, RP0
        movlw   1
        movwf   ANSEL
        movlw   b'00101001'    ; GP1, GP2 and GP4 are outputs
        movwf   TRISIO
        movlw   0x88           ; VDD/4 + 8 * VDD/32
        movwf   VRCON
        bcf     STATUS, RP0
        movlw   0x0E           ; CIS=1, mode 110 keeps GP2 free
        movwf   CMCON
        movlw   .20
        movwf   count
settle
        decfsz  count, f
        goto    settle
sample
        movlw   0x80
        btfsc   CMCON, COUT
        movlw   0x01
        movwf   value
        movlw   .8
        movwf   count
; GP1 reads as zero in this mode. Keep the data bit in W.
next_bit
        movlw   0
        btfsc   value, 7
        movlw   2
        movwf   GPIO
        iorlw   0x10           ; Raise the clock without losing data
        movwf   GPIO
        andlw   0x02
        movwf   GPIO
        rlf     value, f
        decfsz  count, f
        goto    next_bit
        movlw   4
        movwf   GPIO           ; Latch the new LED pattern
        clrf    GPIO
        goto    sample
        end
