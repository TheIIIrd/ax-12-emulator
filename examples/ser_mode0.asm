; AX-12 SER mode 0 wire demo, PIC12F675 at 4 MHz.
; JP2 TxD (GP1 clock), JP4 RxD (GP5 bidirectional), display off.
; Press S2 to read one byte and echo it, LSB first.
; RAM 20h = last byte, 21h = transfer count.
        list p=12f675
        #include <p12f675.inc>
        __config _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_OFF
        cblock 0x20
        payload
        count
        nbits
        tmp
        endc
        org 0
        goto start
        org 4
        retfie
start
        movlw 7
        movwf CMCON
        movlw 0x22
        movwf GPIO
        bsf STATUS,RP0
        clrf ANSEL
        movlw 0x3D
        movwf TRISIO
        bcf OPTION_REG,7
        bcf STATUS,RP0
        clrf payload
        clrf count
idle
        btfsc GPIO,3
        goto idle
        movlw .8
        movwf nbits
rx
        bcf GPIO,1
        bcf STATUS,C
        btfsc GPIO,5
        bsf STATUS,C
        bsf GPIO,1
        rrf payload,f
        decfsz nbits,f
        goto rx
        incf count,f
        movf payload,w
        movwf tmp
        bsf GPIO,5
        bsf STATUS,RP0
        bcf TRISIO,5
        bcf STATUS,RP0
        movlw .8
        movwf nbits
tx
        movlw 2
        btfsc tmp,0
        movlw 0x22
        movwf GPIO
        bcf GPIO,1
        nop
        bsf GPIO,1
        rrf tmp,f
        decfsz nbits,f
        goto tx
        bsf STATUS,RP0
        bsf TRISIO,5
        bcf STATUS,RP0
wait_up
        btfss GPIO,3
        goto wait_up
        goto idle
        end
