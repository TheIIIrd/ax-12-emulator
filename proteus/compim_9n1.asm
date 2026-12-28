; PIC12F675 U1, 4 MHz. COMPIM 8N1 on GP5/GP1, 9600 baud.
; GP0 -> U2 GP5, GP4 <- U2 GP1. U2 runs uart_9n1.hex.
; Commands 1/2/3 select 041/141/1FF. Return A/B/C or !.
; 20h command, 21h echo mismatch, 22h passed count.
        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_OFF

command equ     0x20
mismatch equ    0x21
passed  equ     0x22
frame_l equ     0x27
frame_h equ     0x28
payload equ     0x23
bits    equ     0x24
ticks   equ     0x25

        org     0
        goto    start
        org     4
        retfie
start
        movlw   7
        movwf   CMCON
        movlw   3
        movwf   GPIO            ; GP1 and GP0 idle high
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00111100'     ; GP5 and GP4 receive
        movwf   TRISIO
        bcf     OPTION_REG, 7
        bcf     STATUS, RP0
        clrf    passed
        clrf    mismatch
        clrf    command
; Require an idle high level before accepting a new start bit.
idle
        btfss   GPIO, 5
        goto    idle
wait_rx
        btfsc   GPIO, 5
        goto    wait_rx
; Reject a short low pulse by checking the middle of the start bit.
check_start
        movlw   .15
        call    wait_n
        btfsc   GPIO, 5
        goto    idle
        movlw   .8
        movwf   bits
; Sample GP5 once per bit. Rotate the first bit into bit 0 over eight reads.
read_bit
        call    delay
        bcf     STATUS, C
        btfsc   GPIO, 5
        bsf     STATUS, C
        rrf     command, f
        nop
        nop
        decfsz  bits, f
        goto    read_bit
        call    delay
        nop
        nop
        btfss   GPIO, 5
        goto    idle
        movf    command,w
        xorlw   '1'
        btfsc   STATUS,Z
        goto    low_ninth
        movf    command,w
        xorlw   '2'
        btfsc   STATUS,Z
        goto    high_ninth
        movf    command,w
        xorlw   '3'
        btfss   STATUS,Z
        goto    idle
        movlw   0xFF
        goto    high_data
high_ninth
        movlw   0x41
high_data
        movwf   frame_l
        movlw   3
        goto    pack
low_ninth
        movlw   0x41
        movwf   frame_l
        movlw   2
pack
; Insert a start zero below D0. D8 and stop occupy bits 9 and 10.
        movwf   frame_h
        bcf     STATUS,C
        rlf     frame_l,f
        rlf     frame_h,f
        clrf    mismatch
        movlw   .11
        movwf   bits
; U2 mirrors the input about half a bit late. Check at +92 us.
shift_bit
        movf    frame_l,w
        andlw   1
        iorlw   2
        movwf   GPIO
        movlw   .28
        call    wait_n
        movf    frame_l,w
        andlw   1
        btfsc   GPIO,4
        xorlw   1
        iorwf   mismatch,f
        nop
        rrf     frame_h,f
        rrf     frame_l,f
        decfsz  bits,f
        goto    shift_bit
        movf    mismatch,f
        movlw   '!'
        btfss   STATUS,Z
        goto    respond
        incf    passed,f
        movf    command,w
        addlw   0x10
respond
        movwf   payload
        call    send
        goto    idle

; Send a low start bit, eight bits LSB first and a high stop bit.
send
        movlw   .8
        movwf   bits
        movlw   1
        movwf   GPIO
        nop
        nop
        nop
        nop
next
        call    delay
        movlw   1
        rrf     payload, f
        btfsc   STATUS, C
        iorlw   2
        movwf   GPIO
        nop
        decfsz  bits, f
        goto    next
        call    delay
        nop
        nop
        nop
        movlw   1
        iorlw   2
        movwf   GPIO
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
wait_n
        movwf   ticks
waitbit
        decfsz  ticks, f
        goto    waitbit
        return
        end
