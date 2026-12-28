; adc_leds.asm - Display the VR1 voltage as a binary value.
; PIC12F675, 4 MHz | AX-12
; How: Sample AN0 repeatedly and display the upper eight ADC bits.
; JP1=Ain, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run. Set VR1 to 0, 2500 and 5000 mV. Expect 00, 80 and FF in hex.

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
        bsf     STATUS, RP0
        movlw   0x11           ; AN0, Fosc/8
        movwf   ANSEL
        movlw   b'00101001'    ; GP1, GP2 and GP4 are outputs
        movwf   TRISIO
        bcf     STATUS, RP0
        movlw   0x07
        movwf   CMCON
        clrf    GPIO
        movlw   1              ; VDD, left justified, AN0 on
        movwf   ADCON0
sample
        movlw   .10
        movwf   count
; Let the sampling capacitor charge before starting conversion.
acquire
        decfsz  count, f
        goto    acquire
        bsf     ADCON0, GO
; Hardware clears GO when the result is ready.
busy
        btfsc   ADCON0, GO
        goto    busy
        movf    ADRESH, w      ; Show bits 9..2
        call    shift
        goto    sample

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
