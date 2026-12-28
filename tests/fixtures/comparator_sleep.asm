; PIC12F675, 4 MHz. GP0 input, GP2 output, MCLR high.
; AX-12: JP1=Ain, JP3=1-Wire, JP5=OFF. Start at 2 V, then 3 V, then 2 V.
; Capture normal and inverted output, then wake once per crossing.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        cblock 0x20
        normal_cm
        normal_gp
        inverse_cm
        inverse_gp
        wakes
        last_cm
        last_gp
        before_ack
        after_ack
        ready
        ticks
        endc
        org 0
        goto start
        org 4
        retfie
start
        clrf GPIO
        bsf STATUS,RP0
        movlw 1
        movwf ANSEL
        bcf TRISIO,2
        movlw 0x88
        movwf VRCON
        bsf PIE1,CMIE
        bcf STATUS,RP0
        clrf wakes
        clrf before_ack
        clrf ready
        movlw 0x0D
        movwf CMCON
        call settle
        movf CMCON,w
        movwf normal_cm
        call gp2
        movwf normal_gp
        bsf CMCON,CINV
        call settle
        movf CMCON,w
        movwf inverse_cm
        call gp2
        movwf inverse_gp
        bcf CMCON,CINV
        call settle
        bsf INTCON,PEIE
; GIE stays clear. Resume after SLEEP without vectoring.
sample
        movf CMCON,w
        movwf last_cm
        bcf PIR1,CMIF
        movf PIR1,w
        andlw 8
        movwf after_ack
        call gp2
        movwf last_gp
        movlw 0xA5
        movwf ready
        sleep
        nop
        movf PIR1,w
        andlw 8
        movwf before_ack
        incf wakes,f
        goto sample
gp2
        movf GPIO,w
        andlw 4
        return
settle
        movlw .24
        movwf ticks
delay
        decfsz ticks,f
        goto delay
        return
        end
