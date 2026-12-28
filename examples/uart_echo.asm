; uart_echo.asm - Test the UART terminal without a loopback wire.
; PIC12F675, 4 MHz | AX-12
; How: Send AX-12 once, then copy the GP5 input level to GP1.
; JP1=S1, JP2=TxD, JP3=LED-Latch, JP4=RxD, JP5=OFF
; Demo: Choose 9600 baud, 8N1, Text mode. Run and wait for AX-12.
;       Send a short word and check TxD. Never connect TX back to RX.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

payload equ     0x20
bits    equ     0x21
ticks   equ     0x22
        org     0
        goto    start
        org     4
        retfie

start
        movlw   7
        movwf   CMCON
        movlw   2
        movwf   GPIO            ; Idle high
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00111101'
        movwf   TRISIO
        bcf     OPTION_REG, 7   ; Pull up GP5
        bcf     STATUS, RP0
        call    delay
        movlw   'A'
        call    send
        movlw   'X'
        call    send
        movlw   '-'
        call    send
        movlw   '1'
        call    send
        movlw   '2'
        call    send
; Mirror the waveform directly. No byte buffer is needed here.
relay
        movlw   0
        btfsc   GPIO, 5         ; Mirror GP5 on GP1
        movlw   2
        movwf   GPIO
        goto    relay

; Send a low start bit, eight bits LSB first and a high stop bit.
send
        movwf   payload
        movlw   .8
        movwf   bits
        bcf     GPIO, 1
        nop
        nop
        nop
        nop
next
        call    delay
        movlw   0
        rrf     payload, f
        btfsc   STATUS, C
        movlw   2
        movwf   GPIO
        nop
        decfsz  bits, f
        goto    next
        call    delay
        nop
        nop
        nop
        nop
        nop
        bsf     GPIO, 1
        call    delay
        nop
        nop
        nop
        nop
        nop
        nop
        nop
        nop
        nop
        return

; The loop and caller padding together set the 9600 baud timing.
delay
        movlw   .30
        movwf   ticks
waitbit
        decfsz  ticks, f
        goto    waitbit
        return
        end
