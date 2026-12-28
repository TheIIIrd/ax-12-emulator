; core_stack.asm - ALU flags, indirect RAM and an interrupt at CALL depth 7.
; PIC12F675, 4 MHz. Any jumpers. RAM 20h..27h holds the result.
; The ISR uses stack slot 8. The completion marker is A5h.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        org 0
        goto start
        org 4
        bcf INTCON,INTF
        incf 0x25,f
        retfie
start
        clrf 0x27
        movlw 0xff
        addlw 1
        movwf 0x20
        movf STATUS,w
        movwf 0x21
        movlw 1
        sublw 0x10
        movwf 0x22
        movf STATUS,w
        movwf 0x23
        movlw 0xa4             ; Bank 1 mirror of RAM 24h
        movwf FSR
        movlw 0x5a
        movwf INDF
        clrf 0x25
        clrf 0x26
        movlw 0x90
        movwf INTCON
        call level1
        movlw 0xa5
        movwf 0x27
        goto $
level1  call level2
        incf 0x26,f
        return
level2  call level3
        incf 0x26,f
        return
level3  call level4
        incf 0x26,f
        return
level4  call level5
        incf 0x26,f
        return
level5  call level6
        incf 0x26,f
        return
level6  call level7
        incf 0x26,f
        return
level7  bsf INTCON,INTF        ; Software request, no external edge
        nop
        incf 0x26,f
        return
        end
