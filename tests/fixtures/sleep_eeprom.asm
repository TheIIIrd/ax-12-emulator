; sleep_eeprom.asm - Wake first on EEPROM completion, then on WDT.
; PIC12F675, 4 MHz. Any jumpers, leave MCLR high.
; RAM 20h: ISR count, 21h/22h: STATUS after each wake.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_ON & _MCLRE_ON
        errorlevel -302
        org 0
        goto start
        org 4
        bcf PIR1,EEIF     ; Bank 0 selected before vectoring
        incf 0x20,f
        retfie
start
        clrf 0x20
        bsf STATUS,RP0
        clrf OPTION_REG   ; WDT 1:1
        bsf PIE1,EEIE
        clrf EEADR
        movlw 0x5a
        movwf EEDATA
        bsf EECON1,WREN
        movlw 0x55
        movwf EECON2
        movlw 0xaa
        movwf EECON2
        bsf EECON1,WR
        bcf EECON1,WREN
        bcf STATUS,RP0
        movlw 0xc0
        movwf INTCON
        sleep
        movf STATUS,w     ; Prefetched before ISR, ISR preserves W
        movwf 0x21
        sleep
        movf STATUS,w
        movwf 0x22
done
        clrwdt
        goto done
        end
