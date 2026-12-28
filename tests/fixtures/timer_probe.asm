; PIC12F675, 4 MHz, MCLR high, no external signals.
; Run 2 ms. Read 20h..2Fh. A5 means done, FF means a missing ISR.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
; Separate the overflow cases. W is dead across each interrupt.
trial   macro dest,preload,branch
        local resume
        clrf INTCON
        movlw dest
        movwf FSR
        movlw 0xff
        movwf INDF
        movlw preload
        movwf TMR0
        movlw 0xa0
        movwf INTCON
        if branch
        goto resume
        nop
        else
        nop
        endif
resume
        variable n=12
        while n>0
        nop
n       set n-1
        endw
        clrf INTCON
        endm
; Independent reads after identical writes. Slot 1 is the first NOP.
slot    macro delay,dest
        clrf TMR0
        variable j=delay
        while j>0
        nop
j       set j-1
        endw
        movf TMR0,w
        movwf dest
        endm
; Run the same Timer1 window with NOP, unchanged write, or T1SYNC.
window  macro dest
        clrf T1CON
        clrf TMR1H
        clrf TMR1L
        movlw 0x31
        movwf T1CON
        nop
        nop
        nop
        if dest == 0x2a
        nop
        else
        if dest == 0x2b
        movwf T1CON
        else
        bsf T1CON,2
        endif
        endif
        nop
        nop
        nop
        nop
        movf TMR1L,w
        movwf dest
        endm
        org 0
        goto start
        org 4
        movf TMR0,w
        movwf INDF
        incf 0x23,f
        bcf INTCON,T0IF
        retfie
start
        clrf 0x2f
        clrf 0x23
        bsf STATUS,RP0
        movlw 0x88
        movwf OPTION_REG
        bcf STATUS,RP0
        trial 0x20,0xff,0
        trial 0x21,0xff,1
        trial 0x22,0xfe,1
        bsf STATUS,RP0
        movlw 0x80
        movwf OPTION_REG
        bcf STATUS,RP0
        slot 1,0x24
        slot 2,0x25
        slot 3,0x26
        slot 4,0x27
        slot 5,0x28
        slot 6,0x29
        window 0x2a
        window 0x2b
        window 0x2c
        movf TMR1L,w
        movwf 0x2d
        clrf 0x2e
        movlw 0xa5
        movwf 0x2f
        goto $
        end
