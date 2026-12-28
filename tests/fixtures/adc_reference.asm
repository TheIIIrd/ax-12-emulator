; adc_reference.asm - Read AN0 with VDD, then with GP1 as VREF.
; Standalone PIC12F675, 4 MHz, VDD = 5 V. No AX-12 jumpers.
; Run --cpu-steps 160 --inputs-mv 2000 4000 with this HEX.
; Read RAM 0x21..0x23 after all samples. Expect 66, 80, 02 (hex).
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        org 0
        movlw 7
        movwf CMCON
        bsf STATUS,RP0
        movlw 0x13             ; Fosc/8, AN0 and AN1
        movwf ANSEL
        bcf STATUS,RP0
        movlw 1
        movwf ADCON0
        call sample
        movwf 0x21
        bsf ADCON0,VCFG        ; GP1 supplies the reference
        call sample
        movwf 0x22
        bsf ADCON0,ADFM        ; Right justify the same input
        call sample
        movwf 0x23
hold
        goto hold
sample
        movlw .12
        movwf 0x20
settle
        decfsz 0x20,f
        goto settle
        bsf ADCON0,GO
wait_adc
        btfsc ADCON0,GO
        goto wait_adc
        movf ADRESH,w
        return
        end
