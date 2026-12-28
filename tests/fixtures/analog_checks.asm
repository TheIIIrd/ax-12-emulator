; PIC12F675, 4 MHz, VDD 5 V, MCLR high. GP0 and GP1 stay inputs.
; GP0/GP1 = 3.75/3 V or 2/4 V. Leave GP2 free. Inspect 20h..2Fh.
; Save CMCON, then both ADC bytes with VDD and external reference.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
check   macro mode,dest
        movlw mode
        movwf CMCON
        call settle
        movf CMCON,w
        movwf dest
        endm
        org 0
        clrf 0x2f
        bsf STATUS,RP0
        movlw 0x13
        movwf ANSEL
        movlw 0x88
        movwf VRCON
        bcf STATUS,RP0
        call settle
        check 1,0x20
        check 0x11,0x21
        check 2,0x22
        check 0x12,0x23
        check 4,0x24
        check 0x14,0x25
        check 6,0x26
        check 0x0e,0x27
        movlw 7
        movwf CMCON
        movlw 0x81
        movwf ADCON0
        call sample
        movwf 0x29
        movf ADRESH,w
        movwf 0x28
        bsf ADCON0,VCFG
        call sample
        movwf 0x2b
        movf ADRESH,w
        movwf 0x2a
        bcf ADCON0,ADFM
        call sample
        movwf 0x2d
        movf ADRESH,w
        movwf 0x2c
        movlw 0xa5
        movwf 0x2f
        goto $
sample
        call settle
        bsf ADCON0,GO
waitadc
        btfsc ADCON0,GO
        goto waitadc
        bsf STATUS,RP0
        movf ADRESL,w
        bcf STATUS,RP0
        return
settle
        movlw .16
        movwf 0x2e
loop
        decfsz 0x2e,f
        goto loop
        return
        end
