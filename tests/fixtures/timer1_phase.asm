; timer1_phase.asm - Check Timer1 prescaler continuity at 4 MHz.
; Set T1SYNC halfway through a 1:8 period with internal clock.
; Any jumpers. After 14 instructions RAM 20h must hold 01h.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        org 0
        clrf TMR1H
        clrf TMR1L
        movlw 0x31
        movwf T1CON
        nop
        nop
        nop
        bsf T1CON,2       ; Tick 4, T1SYNC has no effect on Fosc/4
        nop
        nop
        nop
        nop               ; Tick 8
        movf TMR1L,w
        movwf 0x20
        goto $
        end
