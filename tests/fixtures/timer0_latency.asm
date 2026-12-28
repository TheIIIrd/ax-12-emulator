; timer0_latency.asm - Compare Timer0 interrupt latency at 4 MHz.
; Read TMR0 at the vector after NOP and each cycle of GOTO.
; No I/O. Any jumpers. Reset, run 100 steps, inspect RAM 20h..25h.
; AX-12 expects 02 02 02 A5 00 01. A5 marks completion.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        org 0
        goto start
        org 4
        movf TMR0,w
        movwf INDF
        incf FSR,f
        bcf INTCON,T0IF
        retfie
start
        bsf STATUS,RP0
        movlw 0x88             ; Internal clock, no Timer0 prescaler
        movwf OPTION_REG
        bcf STATUS,RP0
        clrf 0x23
        movlw 0x20
        movwf FSR
        movlw 0xA0
        movwf INTCON
; Two inhibited cycles after each write.
        movlw 0xFF
        movwf TMR0
        nop
        nop
        nop                    ; Overflow on NOP
        movlw 0xFF
        movwf TMR0
        nop
        nop
        goto last_case         ; Overflow on first cycle
        goto failed
last_case
        movlw 0xFE
        movwf TMR0
        nop
        nop
        goto done              ; Overflow on second cycle
        goto failed
done
        clrf INTCON
; Isolate the 1:2 prescaler with interrupts disabled.
        bsf STATUS,RP0
        movlw 0x80
        movwf OPTION_REG
        bcf STATUS,RP0
        clrf TMR0
        nop
        nop
        nop
        movf TMR0,w            ; Fourth read slot after CLRF
        movwf 0x24
        movf TMR0,w            ; Sixth slot
        movwf 0x25
        movlw 0xA5
        movwf 0x23
failed
        goto failed
        end
