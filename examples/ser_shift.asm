; ser_shift.asm - Clock bits into the AX-12 74HC595, then latch.
; PIC12F675, 4 MHz. JP1=S1 JP2=LED-DATA JP3=LED-Latch JP4=S3 JP5=LED
; S1 shifts 0, S3 shifts 1. S2 copies the shift register to LEDs.
; Press and release each button separately. No UART framing.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_OFF
        org 0
        goto start
        org 4
        retfie
start
        movlw 7
        movwf CMCON
        clrf GPIO
        bsf STATUS,RP0
        clrf ANSEL
        movlw 0x29
        movwf TRISIO
        bcf OPTION_REG,7
        bcf STATUS,RP0
        movlw .8
        movwf 0x20
zero
        bsf GPIO,4
        bcf GPIO,4
        decfsz 0x20,f
        goto zero
latch
        bsf GPIO,2
        bcf GPIO,2
release
        movf GPIO,w
        andlw 0x29
        xorlw 0x29
        btfss STATUS,Z
        goto release
idle
        btfss GPIO,3
        goto latch
        movlw 0
        btfss GPIO,0
        goto shift
        movlw 2
        btfsc GPIO,5
        goto idle
shift
        movwf GPIO
        bsf GPIO,4
        bcf GPIO,4
        goto release
        end
