; timer0_phase.asm - Check Timer0 phase while editing GPIO options.
; PIC12F675, 4 MHz. Any jumpers. No external signals required.
; Compare NOP, INTEDG and GPPU. Timer1 provides a timing reference.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
sample  macro dest
        clrf TMR1L
        clrf TMR0
        bsf STATUS,RP0
        nop
        nop
        nop
        nop
        nop
        if dest == 0x20
        nop
        else
        if dest == 0x22
        bsf OPTION_REG,INTEDG
        else
        bcf OPTION_REG,NOT_GPPU
        endif
        endif
        bcf STATUS,RP0
        nop
        nop
        nop
        nop
        nop
        movf TMR0,w
        movwf dest
        movf TMR1L,w
        movwf dest+1
        endm
        org 0
        bsf STATUS,RP0
        movlw 0x82             ; Fosc/4, prescaler 1:8
        movwf OPTION_REG
        bcf STATUS,RP0
        movlw 0x31             ; Timer1, Fosc/4, prescaler 1:8
        movwf T1CON
        sample 0x20
        sample 0x22
        sample 0x24
        movlw 0xa5
        movwf 0x26
        goto $
        end
