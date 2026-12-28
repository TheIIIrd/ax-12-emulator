; T17 - alternate LED banks while GP0 drives the piezo.
; PIC12F675, 4 MHz. JP1=PIEZO, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED.
; Timer0 overflows every 512 us. The main loop uses no registers.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
ticks   equ 0x20
blocks  equ 0x21
bits    equ 0x22
        org 0
        goto start
        org 4
        bcf INTCON,T0IF
        movlw 1
        xorwf GPIO,f
        incfsz ticks,f
        retfie
        incf blocks,f
        movf blocks,w
        andlw 3
        btfss STATUS,Z
        retfie
        call leds
        retfie
start
        bsf STATUS,RP0
        clrf ANSEL
        movlw b'00101000'
        movwf TRISIO
        movlw b'10000000'
        movwf OPTION_REG
        bcf STATUS,RP0
        movlw 7
        movwf CMCON
        clrf GPIO
        clrf ticks
        clrf blocks
        call leds
        clrf TMR0
        movlw b'10100000'
        movwf INTCON
idle
        goto idle
; Clock eight alternating bits. Reverse the first bit every 1024 ticks.
leds
        bcf GPIO,1
        btfsc blocks,2
        bsf GPIO,1
        movlw .8
        movwf bits
        movlw 2
send
        bsf GPIO,4
        bcf GPIO,4
        xorwf GPIO,f
        decfsz bits,f
        goto send
        bsf GPIO,2
        bcf GPIO,2
        return
        end
