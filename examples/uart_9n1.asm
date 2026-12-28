; uart_9n1.asm - Capture a 9-bit word and mirror GP5 on GP1.
; PIC12F675, 4 MHz. JP2=TxD, JP4=RxD, JP5=OFF.
; Manual 9600 baud, 9N1. Try 041 141 and inspect RAM 20h..22h.
; 20h = low byte, 21h = ninth bit, 22h = valid frame count.
; Use the virtual terminal only. Do not wire TxD back to RxD.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        errorlevel -302
lowbyte equ 0x20
ninth   equ 0x21
frames  equ 0x22
payload equ 0x23
bits    equ 0x24
ticks   equ 0x25
        org 0
        goto start
        org 4
        retfie
start
        movlw 7
        movwf CMCON
        movlw 2
        movwf GPIO
        bsf STATUS,RP0
        clrf ANSEL
        movlw 0x3d
        movwf TRISIO
        bcf OPTION_REG,7
        bcf STATUS,RP0
        clrf lowbyte
        clrf ninth
        clrf frames
idle
        btfsc GPIO,5
        goto idle
        movlw .15
        movwf ticks
half
        decfsz ticks,f
        goto half
        btfsc GPIO,5
        goto idle
        clrf GPIO
        movlw .8
        movwf bits
receive
        call delay
        bcf STATUS,C
        btfsc GPIO,5
        bsf STATUS,C
        rrf payload,f
        movlw 0
        btfsc payload,7
        movlw 2
        movwf GPIO
        decfsz bits,f
        goto receive
        call delay
        movlw 0
        btfsc GPIO,5
        movlw 2
        movwf GPIO
        movwf bits
        nop
        nop
        nop
        nop
        call delay
        movlw 2
        movwf GPIO
        btfss GPIO,5
        goto wait_high
        movf payload,w
        movwf lowbyte
        clrf ninth
        btfsc bits,1
        incf ninth,f
        incf frames,f
wait_high
        btfss GPIO,5
        goto wait_high
        goto idle
delay
        movlw .29
        movwf ticks
waitbit
        decfsz ticks,f
        goto waitbit
        return
        end
