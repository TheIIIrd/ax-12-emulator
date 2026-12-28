; piezo_tone.asm - Generate a steady tone on GP0.
; PIC12F675, 4 MHz | AX-12
; How: Each Timer0 overflow toggles GP0. Two overflows make one period.
; JP1=PIEZO, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=OFF
; Demo: Enable sound at low volume and run at 1x. Listen for about 977 Hz.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

        org     0
        goto    start
; Only Timer0 interrupts are enabled. The idle loop uses no saved state.
        org     4
        bcf     STATUS, RP0
        bcf     INTCON, T0IF
        movlw   1
        xorwf   GPIO, f
        retfie

start
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00111110'
        movwf   TRISIO
        movlw   b'10000000'    ; Internal clock, divider 2
        movwf   OPTION_REG
        bcf     STATUS, RP0
        movlw   7
        movwf   CMCON
        clrf    GPIO
        clrf    TMR0
        movlw   b'10100000'    ; Enable TMR0 interrupt
        movwf   INTCON
; All waveform timing comes from the interrupt handler.
idle
        goto    idle
        end
