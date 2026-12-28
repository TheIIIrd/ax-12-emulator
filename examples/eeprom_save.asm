; eeprom_save.asm - Save one VR1 sample across PIC resets.
; PIC12F675, 4 MHz | AX-12
; How: On S3, write the upper eight ADC bits to EEPROM address 00h.
; JP1=Ain, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run with S3 released. Set VR1 to 2500 mV and tap S3 for 0x80.
;       Change VR1 without pressing S3. Tap S2 (MCLR) and check D7.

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
        bsf     STATUS, RP0
; Display the saved byte before accepting a new sample.
        clrf    EEADR
        bsf     EECON1, RD
        movf    EEDATA, w
        call    shift
release_key
        bcf     STATUS, RP0
        btfss   GPIO, 5
        goto    release_key
wait_key
        btfsc   GPIO, 5
        goto    wait_key
        movlw   .10
        movwf   count
acquire
        decfsz  count, f
        goto    acquire
        bsf     ADCON0, GO
convert
        btfsc   ADCON0, GO
        goto    convert
        movf    ADRESH, w
        movwf   value
        bsf     STATUS, RP0
        xorwf   EEDATA, w      ; Skip unchanged values
        btfsc   STATUS, Z
        goto    release_key
        bcf     STATUS, RP0
        bcf     PIR1, EEIF
        bsf     STATUS, RP0
        movf    value, w
        movwf   EEDATA
        bcf     EECON1, WRERR
        bsf     EECON1, WREN
; Keep the unlock sequence and the WR strobe together.
        movlw   0x55
        movwf   EECON2
        movlw   0xAA
        movwf   EECON2
        bsf     EECON1, WR
        bcf     EECON1, WREN
; Wait for the write to finish, then display the byte read back.
writing
        btfsc   EECON1, WR
        goto    writing
        bsf     EECON1, RD
        movf    EEDATA, w
        call    shift
        goto    release_key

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
