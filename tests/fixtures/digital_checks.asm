; PIC12F675, 4 MHz, MCLR high. No other connections.
; Timer0 reads around the first increment, then ALU results and C/DC/Z.
; Inspect 20h..2Eh after 1 ms. A5 marks completion.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
probe   macro opt,delay,dest
        bsf STATUS,RP0
        movlw opt
        movwf OPTION_REG
        bcf STATUS,RP0
        clrf TMR0
        variable n=delay
        while n>0
        nop
n       set n-1
        endw
        movf TMR0,w
        movwf dest
        movf TMR0,w
        movwf dest+1
        endm
save    macro dest
        movwf dest
        movf STATUS,w
        andlw 7
        movwf dest+1
        endm
        org 0
        clrf 0x2e
        probe 0x80,3,0x20
        probe 0x81,5,0x22
        probe 0x82,9,0x24
        movlw 0xff
        addlw 1
        save 0x26
        movlw 0x0f
        addlw 1
        save 0x28
        movlw 1
        sublw 0x10
        save 0x2a
        movlw 1
        sublw 0
        save 0x2c
        movlw 0xa5
        movwf 0x2e
        goto $
        end
