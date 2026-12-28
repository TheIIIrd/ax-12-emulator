; watchdog_reset.asm - Compare watchdog wake-up and reset.
; PIC12F675, 4 MHz | AX-12
; How: A timeout wakes a sleeping PIC but resets a stalled running PIC.
; JP1=S1, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=LED
; Demo: Run with S1 released. D0 blinks. Hold S1 for a second to stall.
;       D7..D1 count resets. Release S1 to resume blinking.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_ON & _MCLRE_ON

value   equ     0x20
count   equ     0x21
leds    equ     0x22
        org     0
        goto    start
        org     4
        retfie

; Check the timeout flag before CLRWDT changes it.
start
        btfss   STATUS, NOT_TO
        goto    timeout
        clrf    leds
        goto    setup
timeout
        movlw   2               ; D7..D1 count watchdog resets
        addwf   leds, f
setup
        clrwdt
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00101001'
        movwf   TRISIO
        movlw   b'10001100'     ; WDT 1:16, nominal 288 ms
        movwf   OPTION_REG
        bcf     STATUS, RP0
        clrwdt
        movlw   7
        movwf   CMCON
        clrf    GPIO
show
        movf    leds, w
        call    shift
        bcf     STATUS, RP0
        btfss   GPIO, 0
        goto    hang
        sleep
        clrwdt
        movlw   1               ; Toggle D0 after each wake
        xorwf   leds, f
        goto    show
; Skip both SLEEP and CLRWDT so the next timeout forces a reset.
hang
        goto    hang            ; Simulate a stalled program

; Send the most significant bit first on GP1. GP4 clocks each bit.
shift
        bcf     STATUS, RP0
        movwf   value
        movlw   .8
        movwf   count
next_bit
        bcf     GPIO, 1
        btfsc   value, 7
        bsf     GPIO, 1
        bsf     GPIO, 4
        bcf     GPIO, 4
        rlf     value, f
        decfsz  count, f
        goto    next_bit
; Latch all eight outputs together after the last clock.
        bsf     GPIO, 2
        bcf     GPIO, 2
        return
        end
