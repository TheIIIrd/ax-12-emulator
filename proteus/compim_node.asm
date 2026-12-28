; compim_node.asm - Drive two LEDs and report B1 to AX-12.
; PIC12F675, 4 MHz | Proteus U1
; How: Decode ASCII 1/2/3 and return A/B/C, lowercase when B1 is down.
; No jumpers on U1. GP5=RX, GP1=TX, GP3=B1, GP0=D1, GP2=D2.
; Demo: Wire U1 and COMPIM as in proteus/README.md. Use 9600 baud, 8N1.
;       Run compim_controller.ax12 on AX-12 with the paired port.
;       Tap S2 on AX-12 to cycle D1, D2 and off. Hold B1 to change pitch.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_OFF

command equ     0x20
leds    equ     0x21
payload equ     0x23
bits    equ     0x24
ticks   equ     0x25
gap     equ     0x26

        org     0
        goto    start
        org     4
        retfie
start
        movlw   7
        movwf   CMCON
        movlw   2
        movwf   GPIO            ; GP1 high, LEDs off
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00101000'     ; GP5 RX, GP3 button
        movwf   TRISIO
        bcf     OPTION_REG, 7
        bcf     STATUS, RP0
        clrf    leds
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
        movf    command, w
        xorlw   '1'
        btfsc   STATUS, Z
        goto    first
        movf    command, w
        xorlw   '2'
        btfsc   STATUS, Z
        goto    second
        movf    command, w
        xorlw   '3'
        btfss   STATUS, Z
        goto    idle            ; Ignore unknown commands
        movlw   0
        goto    apply
first
        movlw   1
        goto    apply
second
        movlw   4
; Set the LEDs while keeping TX high between frames.
apply
        movwf   leds
        iorlw   2
        movwf   GPIO
        movf    command, w
        addlw   0x10            ; '1' -> 'A'
        btfss   GPIO, 3
        iorlw   0x20            ; Lowercase if pressed
        movwf   payload
        movlw   .20
        movwf   gap
; Allow the controller to finish sending before replying.
turnaround
        call    delay
        decfsz  gap, f
        goto    turnaround
        call    send
        goto    idle

; Send a low start bit, eight bits LSB first and a high stop bit.
send
        movlw   .8
        movwf   bits
        movf    leds, w
        movwf   GPIO
        nop
        nop
        nop
        nop
next
        call    delay
        movf    leds, w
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
        movf    leds, w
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
