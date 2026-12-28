; PIC12F675, 4 MHz, MCLR high. No other connections.
; Save TO/PD after power-up, WDT wake and WDT reset. Read 20h..23h.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_ON & _MCLRE_ON
        org 0
        movf STATUS,w
        andlw 0x18
        btfss STATUS,NOT_TO
        goto restarted
        movwf 0x20
        clrf 0x23
        bsf STATUS,RP0
        clrf OPTION_REG
        bcf STATUS,RP0
        sleep
        movf STATUS,w
        andlw 0x18
        movwf 0x21
        clrwdt
        goto $
restarted
        movwf 0x22
        movlw 0xa5
        movwf 0x23
hold
        clrwdt
        goto hold
        end
