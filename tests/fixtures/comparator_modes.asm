; comparator_modes.asm - Compare PIC12F675 modes 010, 100 and 110.
; GP0 is the test input. GP1 drives low, then high. CVREF = 2.5 V.
; AX-12: JP1=Ain, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=OFF.
; Set VR1 to 3750 mV before reset. Run 200 steps and inspect RAM 20h..26h.
; Expect 42 44 02 04 00 01 0E. Leave GP1 unloaded on a standalone PIC.
        list p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON
        org 0
        clrf GPIO
        bsf STATUS, RP0
        clrf ANSEL             ; Only CMCON masks digital inputs
        bcf TRISIO, 1
        movlw 0x88
        movwf VRCON
        bcf STATUS, RP0
        movlw .12
        movwf 0x27
settle
        decfsz 0x27, f
        goto settle
; GP1 low. Save both comparator results and digital GP0 reads.
        movlw 2
        movwf CMCON
        nop
        movf CMCON, w
        movwf 0x20
        movf GPIO, w
        andlw 1
        movwf 0x24
        movlw 4
        movwf CMCON
        nop
        movf CMCON, w
        movwf 0x21
        movf GPIO, w
        andlw 1
        movwf 0x25
; GP1 high. Repeat both comparisons.
        movlw 2
        movwf GPIO
        movwf CMCON
        nop
        movf CMCON, w
        movwf 0x22
        movlw 4
        movwf CMCON
        nop
        movf CMCON, w
        movwf 0x23
; Use GP0 as VIN- and the internal reference as VIN+.
        movlw 0x0E
        movwf CMCON
        nop
        movf CMCON, w
        movwf 0x26
hold
        goto hold
        end
